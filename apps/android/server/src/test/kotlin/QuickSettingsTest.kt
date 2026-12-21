package dev.rustinput.server

import java.util.concurrent.CountDownLatch
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import org.junit.Assert.*
import org.junit.Test

class QuickSettingsTest {
    @Test fun readsDefaultDisplayAndIgnoresUnrelatedWindows() {
        val header = "  Window #0 Window{abc u0 NotificationShade}:"
        assertEquals(true, shadeVisible(sequenceOf(
            header, "mDisplayId=1 mSession=...", "isVisible=false",
            header, "mDisplayId=0 mSession=...", "fl=HARDWARE_ACCELERATED", " isVisible=true"
        )))
        assertEquals(false, shadeVisible(sequenceOf(header, " isVisible=false")))
        assertEquals(false, shadeVisible(sequenceOf(header, "fl=NOT_FOCUSABLE", "isVisible=true")))
        assertNull(shadeVisible(sequenceOf("Window #0 Window{abc u0 StatusBar}:", "isVisible=true")))
        assertNull(shadeVisible(sequenceOf("Permission denied")))
    }

    @Test fun everyPressUsesActualVisibilityIncludingManualChanges() {
        val results = LinkedBlockingQueue<String>()
        val visible = LinkedBlockingQueue(listOf(false, true, true, false, false))
        val panel = QuickSettings({ visible.remove() }, results::offer)
        for (expected in listOf("expand-settings", "collapse", "collapse", "expand-settings", "expand-settings")) {
            panel.toggle()
            assertEquals(expected, results.poll(2, TimeUnit.SECONDS))
        }
    }

    @Test fun missingReadbackUsesOnlySuccessfulCommandsInThisSession() {
        val results = LinkedBlockingQueue<String>()
        var attempt = 0
        val panel = QuickSettings({ throw SecurityException() }) {
            results.offer(it)
            ++attempt != 1
        }
        for (expected in listOf("expand-settings", "expand-settings", "collapse")) {
            panel.toggle()
            assertEquals(expected, results.poll(2, TimeUnit.SECONDS))
        }
    }

    @Test fun secondPressDuringQueryClosesAndReleaseCancelsStaleQuery() {
        val entered = CountDownLatch(1)
        val resume = CountDownLatch(1)
        val results = LinkedBlockingQueue<String>()
        var reads = 0
        val panel = QuickSettings({
            if (++reads == 1) {
                entered.countDown()
                resume.await(2, TimeUnit.SECONDS)
            }
            reads == 2
        }, results::offer)
        panel.toggle()
        assertTrue(entered.await(2, TimeUnit.SECONDS))
        panel.toggle()
        resume.countDown()
        assertEquals("expand-settings", results.poll(2, TimeUnit.SECONDS))
        assertEquals("collapse", results.poll(2, TimeUnit.SECONDS))
        panel.toggle()
        panel.release()
        assertNull(results.poll(500, TimeUnit.MILLISECONDS))
    }
}
