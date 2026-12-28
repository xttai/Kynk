package dev.rustinput.controller

import com.flyfishxu.kadb.Kadb
import kotlinx.coroutines.*
import okio.Buffer
import okio.buffer
import okio.sink
import okio.source
import org.junit.Assert.*
import org.junit.Test
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.nio.ByteBuffer
import java.util.concurrent.CompletableFuture

// Scripted adbd peer on loopback. No physical device, credentials or host ADB daemon involved.
class TransportTest {
    private val apk = ByteArray(16384) { it.toByte() }
    private val reported = CompletableFuture<Unit>()

    @Test(timeout = 20000) fun deployControlAndRemove() = testMirror(StreamOptions(hostAudio=false, lockAfterControl=false), lock=false)
    @Test(timeout = 20000) fun forwardSoundAndControl() = testMirror(StreamOptions(), lock=true)

    @Test(timeout = 20000) fun lockOnlyAfterReleasingTouches() = testMirror(StreamOptions(hostAudio=false), lock=true)

    private fun testMirror(options: StreamOptions, lock: Boolean) = runBlocking {
        val hostAudio = options.hostAudio
        ServerSocket(0, 1, InetAddress.getByName("127.0.0.1")).use { listener ->
            listener.soTimeout = 8000
            val server = async(Dispatchers.IO) { listener.accept().use { respond(it,hostAudio,lock) } }
            Kadb.create("127.0.0.1", listener.localPort, connectTimeout = 1000).use { adb ->
                val target = Target.connect("test", 1, false, adb)
                assertEquals("Tablet", target.model)
                assertTrue(target.checkOnline())
                val session = MirrorSession(options)
                val heard = CompletableFuture<Int>()
                val audioClosed = CompletableFuture<Unit>()
                val audio = object : AudioOutput {
                    override fun play(block: ByteBuffer) { heard.complete(block.int) }
                    override fun close() { audioClosed.complete(Unit) }
                }
                val denied = CompletableFuture<Unit>()
                session.onTouchDenied = { denied.complete(Unit) }
                val size = VideoSize(1080, 1920)
                val output = object : VideoOutput {
                    override fun configure(size: VideoSize) { assertEquals(1080, size.width) }
                    override fun close() {}
                    override fun frame(source: okio.BufferedSource, length: Int, pts: Long, config: Boolean, keyFrame: Boolean) {
                        check(keyFrame && length == 4 && pts == 123L)
                        check(source.readInt() == 1)
                        session.frameRendered()
                    }
                }
                val client = launch { target.control(session, output, { check(hostAudio); audio }) { apk.inputStream() } }
                withTimeout(5000) {
                    while (!session.rendered) delay(5)
                    session.offer(Touch(3, Touch.DOWN, 90, 400, size))
                    while (!reported.isDone || !denied.isDone || (hostAudio && !heard.isDone)) delay(5)
                    session.stop()
                }
                client.join()
                assertFalse(session.lockUnconfirmed)
                assertEquals(hostAudio,audioClosed.isDone)
                assertEquals(hostAudio,heard.isDone)
                if (hostAudio) assertEquals(12345,heard.get().toInt())
                // Only a simulated peer receives this request.
                assertEquals(ExitResult.REQUESTED,target.disableWirelessOnExit())
                server.await()
                assertFalse(session.failed)
            }
        }
    }

    private fun respond(peer: Socket, hostAudio: Boolean, lock: Boolean) {
        peer.soTimeout = 7000
        val socket = peer.source().buffer()
        val out = peer.sink().buffer()
        val streams = mutableMapOf<Int,String>()
        var path = ""
        var videoId = 0
        var videoLocal = 0
        var soundId = 0
        var disabled = false
        var shellId = 0
        var shellLocal = 0
        var released = false
        var locked = false
        var cleaned = false
        var remote = 0
        val sync = Buffer()
        fun packet(cmd: String, a: Int, b: Int, payload: ByteArray = byteArrayOf()) {
            val command = Buffer().writeUtf8(cmd).readIntLe()
            out.writeIntLe(command).writeIntLe(a).writeIntLe(b)
                .writeIntLe(payload.size).writeIntLe(0).writeIntLe(command.inv()).write(payload).flush()
        }
        fun stdout(text: String, exit: Boolean = true) = Buffer().apply {
            writeByte(1).writeIntLe(text.length).writeUtf8(text)
            if (exit) writeByte(3).writeIntLe(1).writeByte(0)
        }.readByteArray()
        while (true) {
            val cmd = socket.readUtf8(4)
            val local = socket.readIntLe()
            val id = socket.readIntLe()
            val length = socket.readIntLe()
            socket.skip(8)
            val data = socket.readByteArray(length.toLong())
            when (cmd) {
                "CNXN" -> packet("CNXN", 0x01000001, 1024*1024, "device::features=shell_v2".toByteArray())
                "OPEN" -> {
                    val address = String(data).trimEnd('\u0000')
                    streams[local] = address
                    packet("OKAY", ++remote, local)
                    when {
                        address.startsWith("shell,v2,raw:getprop ") ->
                            packet("WRTE",remote,local,stdout("Tablet\nKynk\n15\n35\n"))
                        address == "shell,v2,raw:true" -> packet("WRTE", remote, local, stdout(""))
                        address == "sync:" -> Unit
                        address.startsWith("shell,v2,raw:CLASSPATH=") -> {
                            shellId = remote
                            shellLocal = local
                            check(address.startsWith("shell,v2,raw:CLASSPATH=$path app_process / com.genymobile.scrcpy.Server 4.0 "))
                            check("max_size=1600 max_fps=45 video_bit_rate=5000000" in address)
                            check("cleanup=true" in address)
                            check("clipboard_autosync=false" in address)
                            check((if (hostAudio) "audio=true audio_source=output audio_codec=raw" else "audio=false") in address)
                        }
                        address.startsWith("localabstract:") -> {
                            check(address == "localabstract:scrcpy_" + path.substringAfter("kynk-").substringBefore('.'))
                            if (videoId == 0) {
                                videoId = remote
                                videoLocal = local
                                packet("WRTE",remote,local,byteArrayOf(0))
                            } else if (hostAudio && soundId == 0) {
                                soundId = remote
                                val pcm = Buffer().writeInt(0x00726177).writeLong(1000).writeInt(4).writeInt(12345)
                                packet("WRTE",soundId,local,pcm.readByteArray())
                            } else {
                                val frame = Buffer().writeUtf8("h264").writeInt(Int.MIN_VALUE).writeInt(1080).writeInt(1920)
                                    .writeLong((1L shl 61) or 123).writeInt(4).writeInt(1).readByteArray()
                                packet("WRTE",videoId,videoLocal,frame)
                            }
                        }
                        address == "shell,v2,raw:input keyevent KEYCODE_SLEEP" -> {
                            check(lock && released && !locked)
                            locked = true
                            packet("WRTE",remote,local,stdout(""))
                        }
                        address == "shell,v2,raw:rm -f $path" -> {
                            check(released && lock == locked)
                            cleaned = true
                            packet("WRTE",remote,local,stdout(""))
                        }
                        address == "shell,v2,raw:settings get global adb_wifi_enabled" -> {
                            check(cleaned)
                            packet("WRTE",remote,local,stdout("1\n"))
                        }
                        address == "shell,v2,raw:settings put global adb_wifi_enabled 0" -> {
                            check(cleaned)
                            disabled = true
                            packet("WRTE",remote,local,stdout(""))
                        }
                        else -> error("Unexpected service")
                    }
                }
                "WRTE" -> {
                    packet("OKAY", id, local)
                    val address = streams.getValue(local)
                    when {
                        address == "sync:" -> {
                            if (path.isNotEmpty()) continue // QUIT
                            sync.write(data)
                            if (sync.size < apk.size + 32) continue
                            check(sync.readUtf8(4) == "SEND")
                            path = sync.readUtf8(sync.readIntLe().toLong()).substringBefore(',')
                            check(path.matches(Regex("/data/local/tmp/kynk-[0-9a-f]{8}[.]jar")))
                            val sent = Buffer()
                            while (sync.readUtf8(4) == "DATA") sent.write(sync, sync.readIntLe().toLong())
                            assertArrayEquals(apk, sent.readByteArray())
                            packet("WRTE",id,local,Buffer().writeUtf8("OKAY").writeIntLe(0).readByteArray())
                        }
                        address.startsWith("localabstract:") -> {
                            check(id != videoId && id != soundId)
                            val action = if (reported.isDone) Touch.UP else Touch.DOWN
                            assertArrayEquals(Touch(3,action,90,400,VideoSize(1080,1920)).encode(),data)
                            if (action == Touch.UP) released = true else {
                                packet("WRTE",shellId,shellLocal,stdout("Requires INJECT_", false))
                                packet("WRTE",shellId,shellLocal,stdout("EVENTS permission", false))
                                reported.complete(Unit)
                            }
                        }
                    }
                }
                "CLSE" -> {
                    streams.remove(local)
                    if (disabled) return
                }
            }
        }
    }
}
