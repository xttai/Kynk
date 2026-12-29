package dev.rustinput.server

import org.junit.Assert.*
import org.junit.Test

class AdjustmentGuardTest {
    private var clock = 0L
    private var level: Level? = Level(5f, 0f, 10f)
    private val scheduled = ArrayDeque<Pair<Long, () -> Unit>>()
    private val reports = mutableListOf<Int>()
    private fun schedule(delay: Long, task: () -> Unit) { scheduled.addLast(delay to task) }
    private val guard = AdjustmentGuard({ level }, ::schedule, { clock })

    private fun press(id: Int) {
        Server.control(id, { reports.add(it.single().toInt() and 0xff) }, guard) {}
    }

    private fun tick() {
        val (delay, task) = scheduled.removeFirst()
        clock += delay
        task()
    }

    @Test fun immediateF8AfterF7RetriesOnlyTheSwallowedIncrease() {
        press(7)
        clock += 75
        level = Level(4f, 0f, 10f)
        press(8)
        tick() // stale F7
        tick()
        tick()
        assertEquals(listOf(32, 0, 64, 0, 64, 0), reports)
        assertTrue(scheduled.isEmpty())
    }

    @Test fun quickReversalThatWorkedOrLostControlNeverRepeats() {
        press(7)
        press(8)
        level = Level(6f, 0f, 10f)
        tick()
        tick()
        assertTrue(scheduled.isEmpty())
        guard.cancel()
        press(8)
        guard.cancel()
        tick()
        assertTrue(scheduled.isEmpty())
        assertEquals(listOf(32, 0, 64, 0, 64, 0), reports)
    }

    @Test fun unchangedIsRetriedOnlyOnceAndAlwaysReleased() {
        for (id in 5..8) {
            clock += 1000
            reports.clear()
            press(id)
            val bit = Server.navigationKey(id)
            tick()
            assertEquals(listOf(bit, 0), reports)
            tick()
            assertEquals(listOf(bit, 0, bit, 0), reports)
            assertTrue(scheduled.isEmpty())
        }
    }

    @Test fun muteCancelsPendingVolumeRetryAndTapsOncePerPress() {
        press(6)
        tick()
        press(9)
        tick()
        clock += 1000
        press(9)
        assertTrue(scheduled.isEmpty())
        assertEquals(listOf(16, 0, 128, 0, 128, 0), reports)
    }

    @Test fun lateChangePreventsDuplicate() {
        press(7)
        tick()
        level = Level(4f, 0f, 10f)
        tick()
        assertEquals(listOf(32, 0), reports)
    }

    @Test fun shortBurstIgnoredByPanelGetsOnlyOneRetry() {
        for (id in 5..8) {
            clock += 1000
            reports.clear()
            press(id)
            tick()
            clock += 90
            press(id)
            clock += 50
            press(id)
            val (delay, retry) = scheduled.removeFirst()
            clock += delay - 140
            retry()
            val bit = Server.navigationKey(id)
            assertEquals(List(4) { listOf(bit, 0) }.flatten(), reports)
            assertTrue(scheduled.isEmpty())
        }
    }

    @Test fun recentRepeatOrMovedLevelSuppressesRetry() {
        press(5)
        tick()
        clock = 250
        press(5)
        clock = 610
        press(5)
        clock = 640
        scheduled.removeFirst().second()
        assertEquals(listOf(8, 0, 8, 0, 8, 0), reports)
        assertTrue(scheduled.isEmpty())
        press(7)
        tick()
        press(7)
        level = Level(4f, 0f, 10f)
        tick()
        assertEquals(listOf(8, 0, 8, 0, 8, 0, 32, 0, 32, 0), reports)
        assertTrue(scheduled.isEmpty())
    }

    @Test fun firstKeyAlreadyWorked() {
        press(6)
        level = Level(6f, 0f, 10f)
        tick()
        assertTrue(scheduled.isEmpty())
        assertEquals(listOf(16, 0), reports)
    }

    @Test fun releaseDuringSecondReadInvalidatesTheTap() {
        lateinit var subject: AdjustmentGuard
        var reads = 0
        subject = AdjustmentGuard({
            if (++reads == 3) subject.cancel()
            level
        }, ::schedule, { clock })
        Server.control(8, { reports.add(it.single().toInt()) }, subject) {}
        tick()
        tick()
        assertEquals(listOf(64, 0), reports)
    }

    @Test fun otherStreamChangeOrFailedReadPreventsRetry() {
        press(5)
        level = level!!.copy(otherStreams = listOf(3))
        tick()
        press(7)
        level = null
        tick()
        assertTrue(scheduled.isEmpty())
        assertEquals(listOf(8, 0, 32, 0), reports)
    }

    @Test fun repeatsReversalPanelAndReleaseCancelPendingWork() {
        press(5)
        press(5)
        press(6)
        tick()
        press(7)
        press(4)
        tick()
        clock += 1000
        press(8)
        tick()
        guard.cancel()
        tick()
        assertEquals(listOf(8, 0, 8, 0, 16, 0, 32, 0, 64, 0), reports)
        assertTrue(scheduled.isEmpty())
    }

    @Test fun limitsReadFailuresAndInvalidLevelsStillSendOneTap() {
        level = Level(0.49975565f, 0.0017f, 0.49975574f)
        press(8)
        level = Level(0f, 0f, 15f)
        press(5)
        clock += 1000
        level = Level(Float.NaN, 0f, 1f)
        press(7)
        val denied = AdjustmentGuard({ throw SecurityException() }, ::schedule)
        Server.control(6, { reports.add(it.single().toInt()) }, denied) {}
        assertEquals(listOf(64, 0, 8, 0, 32, 0, 16, 0), reports)
        assertTrue(scheduled.isEmpty())
    }

    @Test fun stalledCheckOrFailedWriteDoesNotRetry() {
        press(7)
        clock += 800
        tick()
        guard.press(5) { false }
        assertTrue(scheduled.isEmpty())
        assertEquals(listOf(32, 0), reports)
    }
}
