package dev.rustinput.wire

import org.junit.Test
import org.junit.Assert.*

class HeartbeatTest {
    @Test fun sharedVector() {
        val bytes = java.io.File("../../../tests/vectors/ping.hex").readText().trim()
            .chunked(2).map { it.toInt(16).toByte() }.toByteArray()
        assertEquals(Heartbeat.PING, Heartbeat.parse(bytes, 1, 2))
        assertThrows(IllegalArgumentException::class.java) { Heartbeat.parse(bytes, 1, 3) }
        bytes[31] = bytes[31].inc()
        assertThrows(IllegalArgumentException::class.java) { Heartbeat.parse(bytes, 1, 2) }
    }
}
