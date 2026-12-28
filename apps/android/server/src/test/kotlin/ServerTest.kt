package dev.rustinput.server
import org.junit.Test
import org.junit.Assert.*

class ServerTest {
    @Test fun navigationKeys() {
        val actions = listOf(1, 2, 3, 5, 6, 7, 8, 9)
        assertEquals(listOf(1, 2, 4, 8, 16, 32, 64, 128), actions.map(Server::navigationKey))
        assertTrue(Reports.NAVIGATION.endsWith("09ea09e90970096f09e2750195088102c0"))
    }
    @Test fun rejectUnknownAction() {
        assertThrows(IllegalArgumentException::class.java) { Server.navigationKey(4) }
        for (id in listOf(-1, 0, 10, 255)) {
            assertThrows(IllegalArgumentException::class.java) { Server.navigationKey(id) }
            assertThrows(IllegalArgumentException::class.java) {
                Server.control(id, null) { fail("Unexpected panel") }
            }
        }
    }
    @Test fun quickSettingsWorksWithoutHidAndNeverSendsAKey() {
        var opened = 0
        Server.control(4, null) { opened++ }
        Server.control(4, { fail("Unexpected HID report") }) { opened++ }
        assertEquals(2, opened)
    }
    @Test fun volumeAndBrightnessTapAndRelease() {
        val reports = mutableListOf<Int>()
        for (action in 5..8) {
            Server.control(action, { reports.add(it.single().toInt()) }) { fail("Unexpected panel") }
        }
        assertEquals(listOf(8, 0, 16, 0, 32, 0, 64, 0), reports)
    }
    @Test fun navigationAlwaysReleases() {
        val reports = mutableListOf<Int>()
        assertFalse(Server.navigate(1) {
            reports.add(it.single().toInt())
            if (it[0].toInt() != 0) throw java.io.IOException()
        })
        assertTrue(Server.navigate(3) { reports.add(it.single().toInt()) })
        assertEquals(listOf(1, 0, 4, 0), reports)
    }
    @Test fun textLimits() {
        assertTrue(CopyText.valid("复制 → paste 🌏"))
        assertFalse(CopyText.valid("bad\u0000text"))
        assertFalse(CopyText.valid("文".repeat(90000)))
        assertTrue(CopyText.valid("x".repeat(CopyText.LIMIT)))
    }
    @Test fun selfCheck() { assertTrue(Server.selfCheck()) }
    @Test(expected = IllegalArgumentException::class)
    fun rejectUnknownMode() { Server.main(arrayOf("--unknown")) }
}
