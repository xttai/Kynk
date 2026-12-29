package dev.rustinput.server

import dev.rustinput.wire.Heartbeat
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.EOFException
import java.io.PipedInputStream
import java.io.PipedOutputStream
import java.nio.ByteBuffer
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong
import org.junit.Assert.*
import org.junit.Test

class InputChannelTest {
    private val events = mutableListOf<Int>()
    private val replies = ByteArrayOutputStream()

    private val watchdog = AtomicLong()
    private val budgets = mutableListOf<Long>()
    private val received = mutableListOf<Pair<Int, Boolean>>()
    private val tasks = mutableListOf<Pair<Long, Runnable>>()
    private abstract class TestDevices : InputDevices {
        override fun scheduleRelease(delayNanos: Long, task: Runnable) = error("Unexpected timer")
    }
    private fun wireless(vararg samples: Triple<Int, Int, Long>) {
        val bytes = ByteArrayOutputStream()
        samples.forEachIndexed { i, (_, kind, value) ->
            val payload = when (kind) {
                3 -> ByteArray(7).also { it[0] = value.toByte() }
                4 -> ByteArray(8).also { it[2] = value.toByte() }
                6 -> byteArrayOf(value.toByte())
                10 -> ByteBuffer.allocate(8).putLong(value).array()
                else -> byteArrayOf()
            }
            bytes.write(Heartbeat.header(kind, 7, i + 1L, payload))
            bytes.write(payload)
        }
        var index = 0
        val clock = java.util.function.LongSupplier {
            if (index > 0) budgets.add(watchdog.get() - samples[index - 1].first * 1_000_000L)
            samples[index++].first * 1_000_000L
        }
        serveInput(DataInputStream(bytes.toByteArray().inputStream()), replies, 7, watchdog, true, clock) {
            events.add(9)
            object : InputDevices {
                override fun report(kind: Int, data: ByteArray) {
                    received.add(kind to data.all { it == 0.toByte() })
                    events.add(kind)
                }
                override fun scheduleRelease(delayNanos: Long, task: Runnable) {
                    tasks.add(delayNanos to task)
                }
                override fun close() { events.add(8) }
            }
        }
    }

    @Test fun outageRejectsOldInputUntilConfirmedRoundTrip() {
        wireless(
            Triple(0, 9, 0), Triple(200, 10, 0), Triple(2500, 3, 1),
            Triple(2501, 10, 2), Triple(2502, 4, 7), Triple(2503, 6, 1),
            Triple(2504, 10, 2), Triple(2510, 10, 4), Triple(2520, 3, 0), Triple(2530, 5, 0)
        )
        assertEquals(listOf(9, 3, 8), events)
        val bytes = replies.toByteArray()
        val kinds = listOf(2L, 4L, 7L, 8L).mapIndexed { i, seq ->
            Heartbeat.parse(bytes.copyOfRange(32 * i, 32 * (i + 1)), 7, seq)
        }
        assertEquals(listOf(2, 11, 11, 2), kinds)
        assertEquals(6_000_000_000L, budgets[1])
    }

    @Test fun pressedDevicesAndStandbyKeepShortWatchdog() {
        wireless(
            Triple(0, 9, 0), Triple(200, 10, 0), Triple(300, 4, 7),
            Triple(400, 10, 2), Triple(500, 4, 0), Triple(510, 3, 1),
            Triple(600, 10, 4), Triple(700, 3, 0), Triple(800, 8, 0), Triple(900, 5, 0)
        )
        assertEquals(listOf(6L, 6L, 2L, 2L, 6L, 2L, 2L, 6L, 2L), budgets.map { it / 1_000_000_000L })
        assertEquals(1, tasks.size)
        tasks.single().second.run()
        assertEquals(listOf(9, 4, 4, 3, 3, 8), events)
    }

    @Test fun lateReaderReleasesBothBeforeBacklogAndCanContinue() {
        wireless(
            Triple(0, 9, 0), Triple(200, 10, 0), Triple(300, 3, 1), Triple(310, 4, 7),
            Triple(1450, 3, 1), Triple(1451, 10, 2), Triple(1452, 4, 8), Triple(1453, 6, 1),
            Triple(1460, 10, 6), Triple(1470, 4, 9), Triple(1480, 4, 0), Triple(1490, 5, 0)
        )
        assertEquals(listOf(3 to false, 4 to false, 3 to true, 4 to true, 4 to false, 4 to true), received)
        assertEquals(listOf(9, 3, 4, 3, 4, 4, 4, 8), events)
        val bytes = replies.toByteArray()
        assertEquals(Heartbeat.RESYNC, Heartbeat.parse(bytes.copyOfRange(32,64),7,6))
        assertEquals(Heartbeat.PONG, Heartbeat.parse(bytes.copyOfRange(64,96),7,9))
    }

    @Test fun staleReleaseCannotTouchNextAttachment() {
        wireless(
            Triple(0, 9, 0), Triple(100, 4, 7), Triple(150, 8, 0),
            Triple(200, 9, 0), Triple(250, 3, 1), Triple(270, 5, 0)
        )
        assertEquals(2, tasks.size)
        tasks.forEach { it.second.run() }
        assertEquals(listOf(9, 4, 8, 9, 3, 8), events)
    }

    @Test fun independentReleaseWhileReaderBlocksMidFrame() {
        val incoming = PipedInputStream()
        val writer = PipedOutputStream(incoming)
        val worker = Executors.newSingleThreadExecutor()
        val timer = Executors.newSingleThreadScheduledExecutor()
        val released = CountDownLatch(2)
        val scheduled = CountDownLatch(1)
        val started = System.nanoTime()
        val device = object : InputDevices {
            override fun report(kind: Int, data: ByteArray) {
                val neutral = data.all { it == 0.toByte() }
                received.add(kind to neutral)
                if (neutral) released.countDown()
            }
            override fun scheduleRelease(delayNanos: Long, task: Runnable) {
                timer.schedule(task, delayNanos, TimeUnit.NANOSECONDS)
                scheduled.countDown()
            }
            override fun close() { events.add(8) }
        }
        val reader = worker.submit {
            serveInput(DataInputStream(incoming), replies, 7, watchdog, wireless = true) { device }
        }
        try {
            writer.write(frames(9, 4, 3))
            val probe = Heartbeat.header(10, 7, 4, ByteArray(8)) + ByteArray(8)
            writer.write(probe, 0, 17)
            writer.flush()
            assertTrue(scheduled.await(1, TimeUnit.SECONDS))
            assertTrue(released.await(1700, TimeUnit.MILLISECONDS))
            assertTrue(System.nanoTime() - started >= 890_000_000L)
            assertFalse(reader.isDone)
            writer.write(probe, 17, probe.size - 17)
            val ack = ByteBuffer.allocate(8).putLong(4).array()
            writer.write(Heartbeat.header(10, 7, 5, ack) + ack)
            writer.write(Heartbeat.header(6, 7, 6, byteArrayOf(1)) + byteArrayOf(1))
            writer.write(Heartbeat.header(5, 7, 7, byteArrayOf()))
            writer.flush()
            reader.get(2, TimeUnit.SECONDS)
            assertEquals(listOf(4 to false, 3 to false, 3 to true, 4 to true, 6 to false), received)
            assertEquals(listOf(8), events)
            assertEquals(Heartbeat.RESYNC, Heartbeat.parse(replies.toByteArray().copyOfRange(0,32),7,4))
        } finally {
            writer.close()
            worker.shutdownNow()
            timer.shutdownNow()
            incoming.close()
        }
    }

    @Test fun neverTrustFutureAcknowledgement() {
        assertThrows(IllegalArgumentException::class.java) {
            wireless(Triple(0, 9, 0), Triple(200, 10, 0), Triple(1450, 10, 3))
        }
        assertThrows(IllegalArgumentException::class.java) {
            run(Heartbeat.header(10, 7, 1, ByteArray(8)) + ByteArray(8))
        }
    }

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
            object : TestDevices() {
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
            object : TestDevices() {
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
