package dev.rustinput.wire

import org.junit.Test
import org.junit.Assert.*

class HeartbeatTest {
    @Test fun validateReusedFrameAndRejectWrongSessionOrSequence() {
        val data = byteArrayOf(-1, 1, -128, 127, 0, 3, 4)
        val bytes = Heartbeat.header(3, 7, 9, data)
        val buffer = java.nio.ByteBuffer.wrap(bytes)
        Heartbeat.validate(buffer, 7, 9, data)
        assertThrows(IllegalArgumentException::class.java) { Heartbeat.validate(buffer, 8, 9, data) }
        assertThrows(IllegalArgumentException::class.java) { Heartbeat.validate(buffer, 7, 8, data) }
        for (i in bytes.indices) {
            val original = bytes[i]
            bytes[i] = original.inc()
            assertThrows(IllegalArgumentException::class.java) { Heartbeat.validate(buffer, 7, 9, data) }
            bytes[i] = original
        }
        Heartbeat.validate(buffer, 7, 9, data)
    }
    @Test fun sharedVector() {
        val bytes = java.io.File("../../../tests/vectors/ping.hex").readText().trim()
            .chunked(2).map { it.toInt(16).toByte() }.toByteArray()
        assertEquals(Heartbeat.PING, Heartbeat.parse(bytes, 1, 2))
        assertThrows(IllegalArgumentException::class.java) { Heartbeat.parse(bytes, 1, 3) }
        bytes[31] = bytes[31].inc()
        assertThrows(IllegalArgumentException::class.java) { Heartbeat.parse(bytes, 1, 2) }
    }
}
