package dev.rustinput.controller

import org.junit.Assert.*
import org.junit.Test
import java.nio.ByteBuffer

class AndroidControllerTest {
    @Test fun navigationUsesMatchedDownAndUpAndWakeIsNotPowerToggle() {
        val keys = listOf(RemoteKey.BACK,RemoteKey.HOME,RemoteKey.RECENTS,RemoteKey.WAKE)
        for ((key,code) in keys.zip(listOf(4,3,187,224))) {
            val bytes = ByteBuffer.wrap(key.encode())
            for (action in 0..1) {
                assertEquals(0,bytes.get().toInt())
                assertEquals(action,bytes.get().toInt())
                assertEquals(code,bytes.int)
                assertEquals(0,bytes.int)
                assertEquals(0,bytes.int)
            }
            assertEquals(0,bytes.remaining())
        }
    }

    @Test fun toolbarAndTouchAreaNeverOverlap() {
        for (density in listOf(1f,2.75f,3f)) {
            for ((w,h) in listOf(320 to 600,390 to 780,840 to 360,1024 to 690,690 to 1024)) {
                val width = (w*density).toInt()
                val height = (h*density).toInt()
                for (video in listOf(VideoSize(864,1920),VideoSize(1920,864),null)) {
                    val b = mirrorBounds(width,height,density,video)
                    assertTrue(b.x >= 0 && b.y >= 0)
                    assertTrue(b.x+b.draw.width <= width && b.y+b.draw.height <= height)
                    assertEquals(w>h,b.side)
                    if (b.side) {
                        assertTrue(b.x+b.draw.width+b.barWidth+10*density <= width)
                        assertTrue(b.barHeight >= 240*density)
                    } else {
                        assertTrue(b.y+b.draw.height+b.barHeight+8*density <= height)
                        assertTrue(b.barWidth >= 240*density)
                    }
                }
            }
        }
    }

    @Test fun portraitVideoUsesAllSafeHeightOnTablet() {
        val b = mirrorBounds(3200,2050,2.75f,VideoSize(864,1920))
        assertEquals(2050,b.draw.height)
        assertEquals((3200-b.draw.width)/2,b.x)
    }

    @Test fun changedPortOnlyUsesUniqueConnectionOnSameHost() {
        val last = LastDevice("192.0.2.1:54321","model","maker","tag")
        val services = listOf("pair" to "192.0.2.1:12345","connect" to "192.0.2.2:20000",
            "connect" to "192.0.2.1:34567")
        assertEquals("192.0.2.1:34567",last.alternate(services))
        assertNull(last.alternate(services.take(2)))
        assertNull(last.alternate(services+("connect" to "192.0.2.1:55555")))
        assertNull(last.alternate(listOf("connect" to last.address)))
    }

    @Test fun matchingTagsAreScopedToOneController() {
        assertEquals("", deviceTag("salt","unknown"))
        assertEquals("", deviceTag("","demo"))
        assertEquals(deviceTag("a","one"),deviceTag("a","one"))
        assertNotEquals(deviceTag("a","one"),deviceTag("a","two"))
        assertNotEquals(deviceTag("a","one"),deviceTag("b","one"))
    }
}
