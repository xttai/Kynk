package dev.rustinput.server

import android.net.LocalServerSocket
import dev.rustinput.wire.Heartbeat
import java.io.DataInputStream
import java.util.concurrent.atomic.AtomicLong
import kotlin.concurrent.thread
import kotlin.system.exitProcess

object Server {
    internal fun navigationKey(action: Int): Int {
        return when (action) {
            1, 2, 3 -> 1 shl (action - 1)
            // Action 4 toggles Quick Settings independently of the UHID device.
            in 5..9 -> 1 shl (action - 2)
            else -> throw IllegalArgumentException("Unknown HID action")
        }
    }

    internal fun control(
        action: Int, send: ((ByteArray) -> Unit)?, guard: AdjustmentGuard? = null,
        togglePanel: () -> Unit
    ) {
        require(action in 1..9)
        // Only relative adjustments can be retried. A second mute tap would undo the first.
        if (action in 5..8 && guard != null && send != null) {
            guard.press(action) { navigate(action, send) }
            return
        }
        guard?.cancel()
        if (action == 4) {
            togglePanel()
        } else if (send == null || !navigate(action, send)) {
            System.err.println("Android shortcut report failed")
        }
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
                // A header and its payload usually arrive in the same socket read.
                val input = DataInputStream(socket.inputStream.buffered())
                val auth = ByteArray(32)
                input.readFully(auth)
                require(auth.contentEquals(token.toByteArray()))
                val first = input.readUnsignedByte()
                if (first == 67) {
                    require(input.readUnsignedByte() == 1)
                    CopyText().serve(input, java.io.DataOutputStream(socket.outputStream), deadline)
                    return
                }
                // Dedicated input mode. A mixed old/new pair must fail before
                // the old server sees the 'R' prefix that used to create HID.
                require(first == 'I'.code)
                val mode = input.readUnsignedByte()
                require(mode == 1 || mode == 2)
                serveInput(input, socket.outputStream, session, deadline, wireless = mode == 2, attach = ::HidDevices)
            }
        }
    }
}
