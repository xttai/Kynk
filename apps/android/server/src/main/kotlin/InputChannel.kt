package dev.rustinput.server

import dev.rustinput.wire.Heartbeat
import java.io.Closeable
import java.io.DataInputStream
import java.io.OutputStream
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicLong

internal interface InputDevices : Closeable {
    fun report(kind: Int, data: ByteArray)
}

// A transport can outlive many foreground sessions. Only a validated attach
// frame may open UHID. Neither a heartbeat nor a stray input report can do so.
internal fun serveInput(
    input: DataInputStream, output: OutputStream, session: Long,
    deadline: AtomicLong, attach: () -> InputDevices
) {
    val header = ByteArray(32)
    val buffer = ByteBuffer.wrap(header)
    var seq = 1L
    var devices: InputDevices? = null
    try {
        while (true) {
            input.readFully(header)
            val kind = header[6].toInt()
            val expected = when (kind) {
                1, 5, 7, 8, 9 -> 0
                3 -> 7
                4 -> 8
                6 -> 1
                else -> error("Invalid type")
            }
            require(buffer.getInt(24) == expected)
            val data = ByteArray(expected)
            input.readFully(data)
            require(header.contentEquals(Heartbeat.header(kind, session, seq, data)))
            deadline.set(System.nanoTime() + 2_000_000_000L)
            when (kind) {
                1 -> output.write(Heartbeat.encode(Heartbeat.PONG, session, seq))
                5 -> return
                8 -> {
                    val previous = devices
                    devices = null
                    previous?.close()
                }
                9 -> {
                    check(devices == null) { "Input already active" }
                    devices = attach()
                }
                else -> checkNotNull(devices) { "Input not active" }.report(kind, data)
            }
            seq++
        }
    } finally {
        devices?.close()
    }
}
