package dev.rustinput.server
import org.junit.Test
import org.junit.Assert.*

class ServerTest {
    @Test fun navigationKeys() {
        assertEquals(listOf(1, 2, 4), (1..3).map(Server::navigationKey))
    }
    @Test(expected = IllegalArgumentException::class)
    fun rejectUnknownAction() { Server.navigationKey(4) }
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
