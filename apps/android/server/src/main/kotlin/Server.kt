package dev.rustinput.server

import android.net.LocalServerSocket
import dev.rustinput.wire.Heartbeat
import java.io.DataInputStream
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicLong
import kotlin.concurrent.thread
import kotlin.system.exitProcess

object Server {
    internal fun navigationKey(action: Int): Int {
        require(action in 1..3)
        return 1 shl (action - 1)
    }

    // A navigation device failure must not close the keyboard or mouse.
    internal fun navigate(action: Int, send: (ByteArray) -> Unit): Boolean {
        val press = byteArrayOf(navigationKey(action).toByte())
        return try {
            try { send(press) } finally { send(byteArrayOf(0)) }
            true
        } catch (_: java.io.IOException) { false }
    }

    fun selfCheck(): Boolean {
        val frame = Heartbeat.encode(Heartbeat.PONG, 1, 1)
        return Heartbeat.parse(frame, 1, 1) == Heartbeat.PONG
    }

    @JvmStatic fun main(args: Array<String>) {
        if (args.contentEquals(arrayOf("--self-check"))) {
            check(selfCheck())
            println("Kynk Server protocol v${Heartbeat.VERSION} OK")
            return
        }
        require(args.isEmpty())
        val token = readLine() ?: return
        require(token.matches(Regex("[0-9a-f]{32}")))
        val session = token.take(16).toULong(16).toLong()
        val deadline = AtomicLong(System.nanoTime()+10_000_000_000L)
        thread(isDaemon=true) {
            while (System.nanoTime() < deadline.get()) Thread.sleep(200)
            exitProcess(1) // Kernel closes UHID descriptors even on a stalled peer.
        }
        LocalServerSocket("ri_${token.take(16)}").use { listener ->
            println("READY")
            listener.accept().use { socket ->
                require(socket.peerCredentials.uid in setOf(0,2000))
                val source = java.io.PushbackInputStream(socket.inputStream)
                val input = DataInputStream(source)
                val auth = ByteArray(32)
                input.readFully(auth)
                require(auth.contentEquals(token.toByteArray()))
                val first = input.readUnsignedByte()
                if (first == 67) {
                    require(input.readUnsignedByte() == 1)
                    CopyText().serve(input, java.io.DataOutputStream(socket.outputStream), deadline)
                    return
                }
                require(first == 82)
                source.unread(first)
                Hid("Kynk Mouse", Reports.MOUSE, 1, 7).use { mouse ->
                    Hid("Kynk Keyboard", Reports.KEYBOARD, 2, 8).use { keyboard ->
                        val nav = try {
                            Hid("Kynk Navigation", Reports.NAVIGATION, 3, 1)
                        } catch (_: java.io.IOException) { null }
                          catch (_: SecurityException) { null }
                        val wake = try {
                            Hid("Kynk Wake", Reports.WAKE, 4, 1)
                        } catch (_: java.io.IOException) { null }
                          catch (_: SecurityException) { null }
                        try {
                            val header = ByteArray(32)
                            val buffer = ByteBuffer.wrap(header)
                            var seq = 1L
                            while (true) {
                                input.readFully(header)
                                val kind = header[6].toInt()
                                val expected = when (kind) {
                                    1, 5, 7, 8 -> 0
                                    3 -> mouse.size
                                    4 -> keyboard.size
                                    6 -> 1
                                    else -> error("Invalid type")
                                }
                                require(buffer.getInt(24) == expected)
                                val data = ByteArray(expected)
                                input.readFully(data)
                                require(header.contentEquals(Heartbeat.header(kind, session, seq, data)))
                                deadline.set(System.nanoTime()+2_000_000_000L)
                                when (kind) {
                                    1 -> socket.outputStream.write(Heartbeat.encode(2, session, seq))
                                    3 -> mouse.send(data)
                                    4 -> keyboard.send(data)
                                    5 -> return
                                    7 -> if (wake != null) navigate(1, wake::send)
                                    8 -> {
                                        keyboard.send(ByteArray(keyboard.size))
                                        mouse.send(ByteArray(mouse.size))
                                    }
                                    6 -> if (nav == null || !navigate(data[0].toInt(), nav::send)) {
                                        System.err.println("Navigation report failed")
                                    }
                                }
                                seq++
                            }
                        } finally { try { wake?.close() } finally { nav?.close() } }
                    }
                }
            }
        }
    }
}
