package dev.rustinput.controller

import com.flyfishxu.kadb.Kadb
import com.flyfishxu.kadb.shell.AdbShellPacket
import com.flyfishxu.kadb.shell.AdbShellStream
import com.flyfishxu.kadb.stream.AdbStream
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okio.source
import java.io.InputStream
import java.net.InetAddress
import java.net.NetworkInterface
import java.security.SecureRandom

internal data class Endpoint(val host: String, val port: Int) {
    companion object {
        fun parse(address: String): Endpoint {
            val host = address.substringBefore(':')
            val octets = host.split('.')
            require(octets.size == 4 && octets.all {
                val n = it.toIntOrNull()
                n != null && n in 0..255 && n.toString() == it
            })
            require(octets.first().toInt() in 1..223 && octets.first() != "127")
            val port = address.substringAfter(':', "").toInt()
            require(port in 1..65535 && address == "$host:$port")
            return Endpoint(host, port)
        }
    }

    fun requireRemote() {
        require(NetworkInterface.getByInetAddress(InetAddress.getByName(host)) == null)
    }
}

internal data class Target(
    val address: String, val id: Int, val usb: Boolean, val model: String,
    val manufacturer: String, val release: String, val sdk: Int, val adb: Kadb, val tag: String = ""
) {
    val key = "$id:$address"

    companion object {
        suspend fun connect(address: String, id: Int, usb: Boolean, adb: Kadb, salt: String = ""): Target = coroutineScope {
            // Closing the transport also interrupts a blocked ADB authorization or stream open.
            val timeout = launch(Dispatchers.IO) {
                delay(if (usb) 30000 else 10000)
                adb.close()
            }
            try {
                withContext(Dispatchers.IO) {
                    val identify = !usb && salt.isNotEmpty()
                    val result = adb.shell("getprop ro.product.model; getprop ro.product.manufacturer; " +
                        "getprop ro.build.version.release; getprop ro.build.version.sdk" +
                        if (identify) "; getprop ro.serialno" else "")
                    check(result.exitCode == 0)
                    val fields = result.output.trimEnd().lines()
                    check((fields.size == 4 || (identify && fields.size == 5)) && fields.all { it.length <= 128 })
                    val sdk = fields[3].toInt()
                    require(sdk >= 30)
                    Target(address, id, usb, fields[0], fields[1], fields[2], sdk, adb,
                        deviceTag(salt, fields.getOrNull(4).orEmpty()))
                }
            } catch (error: Throwable) {
                withContext(kotlinx.coroutines.NonCancellable + Dispatchers.IO) { adb.close() }
                throw error
            } finally {
                timeout.cancel()
            }
        }
    }

    // A restarted phone may leave a half-open TCP connection. Probe only on explicit refresh.
    suspend fun checkOnline(): Boolean = withContext(Dispatchers.IO) {
        if (!adb.connectionCheck()) return@withContext false
        val timeout = launch(Dispatchers.IO) {
            delay(4000)
            adb.close()
        }
        try {
            adb.shell("true").exitCode == 0
        } catch (_: Exception) {
            false
        } finally {
            timeout.cancel()
        }
    }

    private fun openVideo(socket: String, session: MirrorSession): AdbStream {
        // app_process may still be loading. Only retry a rejected OPEN on a live transport.
        while (!session.stopped && adb.connectionCheck()) {
            try { return adb.open(socket) }
            catch (error: IOException) {
                if (!adb.connectionCheck()) throw error
                Thread.sleep(60)
            }
        }
        throw IOException("Mirror startup cancelled")
    }

    // Drain shell v2 while the server runs. No diagnostic text leaves this method.
    private fun watchServer(shell: AdbShellStream, session: MirrorSession) {
        var tail = ""
        var warned = false
        try {
            while (!session.stopped) {
                val packet = shell.read()
                if (packet is AdbShellPacket.Exit) break
                val text = tail + packet.payload.decodeToString()
                if (!warned && "INJECT_EVENTS" in text) {
                    warned = true
                    session.onTouchDenied()
                }
                // scrcpy 4 reports successful changes once. Match even across shell packets.
                for (line in text.lines()) {
                    when {
                        "Device display turned off" in line -> session.onPowerChanged(false)
                        "Device display turned on" in line -> session.onPowerChanged(true)
                        "Could not set display power" in line -> session.onPowerError()
                    }
                }
                tail = text.substringAfterLast('\n').takeLast(30)
            }
        } catch (_: IOException) {
            // A local close wakes the reader during normal teardown.
        } finally {
            session.fail()
        }
    }

    private fun playAudio(stream: AdbStream, session: MirrorSession, open: () -> AudioOutput) {
        try {
            readAudio(stream.source,session,open)
        } catch (_: Exception) {
            if (!session.stopped) session.onAudioUnavailable()
        } finally {
            // Failure of the playback device must not affect video or touch.
            runCatching { stream.close() }
        }
    }

    suspend fun control(
        session: MirrorSession, output: VideoOutput,
        openAudio: () -> AudioOutput = ::RemoteAudio, server: () -> InputStream
    ) = coroutineScope {
        val watchdog = launch(Dispatchers.IO) {
            while (!session.stopped) {
                delay(300)
                val now = System.nanoTime()
                val write = session.writingSince
                if ((!session.rendered && now - session.waitingSince > 15_000_000_000L) ||
                    (write != 0L && now - write > 3_000_000_000L)) session.fail()
            }
            delay(1500)
            adb.close() // Unblock a stuck OPEN or network write if graceful teardown failed.
        }
        try {
            withContext(Dispatchers.IO) {
                check(adb.connectionCheck())
                val scid = (SecureRandom().nextInt() and Int.MAX_VALUE).toString(16).padStart(8, '0')
                val path = "/data/local/tmp/kynk-$scid.jar"
                val socket = "localabstract:scrcpy_$scid"
                val command = "CLASSPATH=$path app_process / com.genymobile.scrcpy.Server 4.0 " +
                    "scid=$scid tunnel_forward=true ${session.options.audioArguments()} control=true clipboard_autosync=false " +
                    "video_codec=h264 ${session.options.arguments()} " +
                    "send_device_meta=false cleanup=true keep_active=true log_level=info"
                try {
                    server().source().use { adb.push(it, path, 0x124, System.currentTimeMillis()) }
                    if (session.stopped) return@withContext
                    adb.openShell(command).use { shell ->
                        launch(Dispatchers.IO) { watchServer(shell, session) }
                        openVideo(socket, session).use { video ->
                            // The first socket receives a dummy byte before the server accepts control.
                            check(video.source.readByte().toInt() == 0)
                            // scrcpy accepts sockets in video, optional audio, control order.
                            val sound = if (session.options.hostAudio) adb.open(socket) else null
                            sound.use { audio ->
                                if (audio != null) launch(Dispatchers.IO) { playAudio(audio,session,openAudio) }
                                adb.open(socket).use { control ->
                                    val writer = launch(Dispatchers.IO) {
                                        try {
                                            session.writeInputs(control.sink.outputStream())
                                        } catch (_: Exception) {
                                            session.fail()
                                        } finally {
                                            video.close() // Also interrupts the reader on a static screen.
                                        }
                                    }
                                    try {
                                        readVideo(video.source, output) { session.stopped }
                                    } catch (_: Exception) {
                                        session.fail()
                                    } finally {
                                        session.stop()
                                        writer.join()
                                    }
                                }
                            }
                        }
                    }
                } catch (_: Exception) {
                    session.fail()
                } finally {
                    session.stop()
                    // The writer has released touches and restored any blanked display.
                    // SLEEP is idempotent. Never toggle power or reconnect to a saved address.
                    if (session.shouldLock) {
                        session.lockUnconfirmed = !runCatching {
                            check(adb.connectionCheck())
                            val reply = adb.shell("input keyevent KEYCODE_SLEEP")
                            reply.exitCode == 0 && reply.output.isBlank()
                        }.getOrDefault(false)
                    }
                    if (adb.connectionCheck()) runCatching { adb.shell("rm -f $path") }
                }
            }
        } finally {
            watchdog.cancel()
        }
    }
}
