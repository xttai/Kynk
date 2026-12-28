package dev.rustinput.controller

import java.io.Closeable
import java.io.DataInputStream
import java.io.IOException
import java.io.OutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.nio.ByteBuffer
import java.util.UUID

// Only the authorized ADB shell receives the rendezvous via an ordered broadcast.
// Bind to IPv4 loopback, never Wi-Fi. Neither proof is sent to an unverified peer
// together with the other proof. A stale/reused port cannot receive PC audio.
internal class PcStream : Closeable {
    private val listener = ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))
    private val client = UUID.randomUUID().toString().replace("-", "")
    private val server = UUID.randomUUID().toString().replace("-", "")
    val ticket = "kynk1:${listener.localPort}:$client:$server"
    @Volatile private var peer: Socket? = null

    fun receive(ready: () -> Unit, fromPc: Boolean = false, open: () -> AudioOutput) {
        // A PC launch is followed immediately by a ticket request. A manual
        // start gives the user time to go back to the PC and turn on forwarding.
        listener.soTimeout = if (fromPc) 10_000 else 120_000
        listener.accept().use { socket ->
            peer = socket
            if (listener.isClosed) return
            listener.close()
            socket.tcpNoDelay = true
            socket.soTimeout = 4000
            val input = DataInputStream(socket.getInputStream())
            val proof = ByteArray(32)
            input.readFully(proof)
            require(proof.contentEquals(client.toByteArray()))
            open().use { player ->
                val output = socket.getOutputStream()
                output.write(server.toByteArray())
                ready()
                readPcAudio(input, output, player)
            }
        }
    }

    override fun close() {
        runCatching { listener.close() }
        runCatching { peer?.close() }
    }
}

// Big-endian byte count followed by PCM16LE, 48 kHz stereo. Acknowledge each
// block so a stalled receiver cannot accumulate seconds of stale audio in ADB.
internal fun readPcAudio(input: DataInputStream, output: OutputStream, player: AudioOutput) {
    val scratch = ByteArray(4096)
    val block = ByteBuffer.allocateDirect(scratch.size)
    while (true) {
        val size = input.readUnsignedShort()
        if (size == 0xffff) return
        require(size <= scratch.size && size % 4 == 0)
        if (size > 0) {
            input.readFully(scratch, 0, size)
            block.clear()
            block.put(scratch, 0, size).flip()
            // AudioTrack's non-blocking write may consume only part of a burst.
            // This socket has its own IO worker, so we can wait for playback space
            // without stalling touch or video. Never acknowledge a dropped tail.
            player.play(block)
            if (block.hasRemaining()) {
                val start = System.nanoTime()
                while (block.hasRemaining()) {
                    if (System.nanoTime() - start >= 250_000_000L) throw IOException("Audio output stalled")
                    Thread.sleep(2)
                    player.play(block)
                }
            }
        }
        output.write(1) // Also acknowledge idle heartbeats when the PC mixer sleeps.
    }
}
