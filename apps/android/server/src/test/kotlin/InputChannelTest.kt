package dev.rustinput.server

import dev.rustinput.wire.Heartbeat
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.EOFException
import java.util.concurrent.atomic.AtomicLong
import org.junit.Assert.*
import org.junit.Test

class InputChannelTest {
    private val events = mutableListOf<Int>()
    private val replies = ByteArrayOutputStream()

    private fun frames(vararg kinds: Int) = ByteArrayOutputStream().apply {
        kinds.forEachIndexed { index, kind ->
            val data = ByteArray(when (kind) { 3 -> 7; 4 -> 8; 6 -> 1; else -> 0 }) { 1 }
            write(Heartbeat.header(kind, 7, index + 1L, data))
            write(data)
        }
    }.toByteArray()

    private fun run(bytes: ByteArray) {
        serveInput(DataInputStream(bytes.inputStream()), replies, 7, AtomicLong()) {
            events.add(9)
            object : InputDevices {
                override fun report(kind: Int, data: ByteArray) { events.add(kind) }
                override fun close() { events.add(8) }
            }
        }
    }

    @Test fun preparationAndReconnectStayIdle() {
        repeat(2) { run(frames(1, 1, 8, 1, 5)) }
        assertTrue(events.isEmpty())
        assertEquals(6 * 32, replies.size())
    }

    @Test fun onlyExplicitAttachCreatesDevicesAndReleaseClosesThemImmediately() {
        run(frames(1, 9, 1, 7, 3, 4, 6, 8, 8, 1, 9, 4, 5))
        assertEquals(listOf(9, 7, 3, 4, 6, 8, 9, 4, 8), events)
    }

    @Test fun noImplicitAttachForInputOrWake() {
        for (kind in listOf(3, 4, 6, 7)) {
            assertThrows(IllegalStateException::class.java) { run(frames(1, kind)) }
        }
        assertTrue(events.isEmpty())
        assertThrows(IllegalStateException::class.java) { run(frames(9, 8, 7)) }
        assertEquals(listOf(9, 8), events)
    }

    @Test fun validateBeforeOpeningAndCloseOnErrors() {
        assertThrows(IllegalArgumentException::class.java) {
            run(frames(9).also { it[31] = it[31].inc() })
        }
        assertTrue(events.isEmpty())
        assertThrows(EOFException::class.java) { run(frames(9, 1)) }
        assertThrows(IllegalStateException::class.java) { run(frames(9, 9)) }
        assertEquals(listOf(9, 8, 9, 8), events)
    }

    @Test fun badPayloadNeverReachesHidAndPreviousSessionCloses() {
        val input = frames(9, 3, 4, 5)
        val lastKey = 32 + 32 + 7 + 32 + 7
        input[lastKey] = input[lastKey].inc()
        assertThrows(IllegalArgumentException::class.java) { run(input) }
        assertEquals(listOf(9, 3, 8), events)
    }

    @Test fun repeatedReportsRepopulateTheWholeBuffer() {
        val stream = ByteArrayOutputStream()
        val data = ByteArray(8)
        stream.write(Heartbeat.header(9, 7, 1, byteArrayOf()))
        repeat(4096) { i ->
            data.fill(i.toByte())
            stream.write(Heartbeat.header(4, 7, i + 2L, data))
            stream.write(data)
        }
        stream.write(Heartbeat.header(5, 7, 4098, byteArrayOf()))
        var count = 0
        var previous: ByteArray? = null
        serveInput(DataInputStream(stream.toByteArray().inputStream().buffered(47)), replies, 7, AtomicLong()) {
            object : InputDevices {
                override fun report(kind: Int, data: ByteArray) {
                    if (previous != null) assertSame(previous, data)
                    assertEquals(4, kind)
                    assertTrue(data.all { it == count.toByte() })
                    previous = data
                    count++
                }
                override fun close() { events.add(8) }
            }
        }
        assertEquals(4096, count)
        assertEquals(listOf(8), events)
    }
}
