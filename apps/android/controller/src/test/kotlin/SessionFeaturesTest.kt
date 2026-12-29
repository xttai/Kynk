package dev.rustinput.controller

import okio.Buffer
import org.junit.Assert.*
import org.junit.Test
import java.io.EOFException
import java.nio.ByteBuffer

class SessionFeaturesTest {
    @Test fun lockIsOnByDefaultAndRequiresAnActualMirror() {
        val normal = MirrorSession()
        normal.frameRendered()
        normal.stop()
        assertTrue(normal.shouldLock)
        val aborted = MirrorSession()
        aborted.stop()
        assertFalse(aborted.shouldLock)
        val session = MirrorSession(StreamOptions(screenOff = true))
        session.frameRendered()
        session.rendered = false // decoder reset on rotation
        session.stop()
        assertTrue(session.shouldLock)
    }

    @Test fun disablingLockStillWorksWithScreenOff() {
        val session = MirrorSession(StreamOptions(screenOff = true, lockAfterControl = false))
        session.frameRendered()
        session.stop()
        assertFalse(session.shouldLock)
    }

    @Test fun audioIsForwardedByDefaultAndCanBeDisabled() {
        assertTrue(StreamOptions().hostAudio)
        assertEquals("audio=true audio_source=output audio_codec=raw", StreamOptions().audioArguments())
        assertEquals("audio=false",StreamOptions(hostAudio=false).audioArguments())
    }

    @Test fun disabledAudioDoesNotStartPlaybackOrStopMirroring() {
        for (header in 0..1) {
            val session = MirrorSession()
            var warnings = 0
            session.onAudioUnavailable = { warnings++ }
            readAudio(Buffer().writeInt(header),session) { error("Cannot start playback") }
            assertEquals(1,warnings)
            assertFalse(session.stopped)
        }
    }

    @Test fun pcmReadIsBoundedAndReusesStorage() {
        var previous: ByteBuffer? = null
        val session = MirrorSession()
        val sizes = mutableListOf<Int>()
        var released = false
        val source = Buffer().writeInt(0x00726177)
            .writeLong(0).writeInt(4096).write(ByteArray(4096))
            .writeLong(20000).writeInt(4).writeInt(1)
        readAudio(source,session) {
            object : AudioOutput {
                override fun play(block: ByteBuffer) {
                    sizes.add(block.remaining())
                    if (previous != null) {
                        assertSame(previous,block)
                        assertEquals(1,block.int)
                        session.stop()
                    } else {
                        previous = block
                        block.position(block.limit())
                    }
                }
                override fun close() { released = true }
            }
        }
        assertEquals(listOf(4096,4),sizes)
        assertTrue(released)
    }

    @Test fun rejectCorruptAudioAndReleaseResources() {
        var closed = 0
        val player = object : AudioOutput {
            override fun play(block: ByteBuffer) { fail() }
            override fun close() { closed++ }
        }
        fun parse(size: Int) {
            val input = Buffer().writeInt(0x00726177).writeLong(2).writeInt(size)
            readAudio(input,MirrorSession()) { player }
        }
        for (size in listOf(-4,0,3,4097,Int.MAX_VALUE)) {
            assertThrows(IllegalArgumentException::class.java) { parse(size) }
        }
        assertThrows(EOFException::class.java) { parse(4) }
        assertEquals(6,closed)
    }

    @Test fun mirroredPlaybackKeepsRemainderAndStopsDuringShortWrite() {
        val session = MirrorSession()
        val source = Buffer().writeInt(0x00726177).writeLong(0).writeInt(12)
            .writeInt(1).writeInt(2).writeInt(3)
        val heard = mutableListOf<Int>()
        readAudio(source,session) {
            object : AudioOutput {
                override fun play(block: ByteBuffer) {
                    heard.add(block.int)
                    if (heard.size == 2) session.stop()
                }
                override fun close() {}
            }
        }
        assertEquals(listOf(1,2),heard)
    }

    @Test fun startupReserveIsBoundedAndDecaysOnlyAfterStablePlayback() {
        val reserve = AudioReserve()
        assertEquals(25,reserve.millis)
        repeat(9) { reserve.observe(it+1) }
        assertEquals(50,reserve.millis)
        repeat(19) { assertFalse(reserve.observe(9)) }
        assertTrue(reserve.observe(9))
        assertEquals(45,reserve.millis)
        repeat(200) { reserve.observe(9) }
        assertEquals(25,reserve.millis)
    }

    @Test fun onlySelectedOnlineWirelessPeerWithOptInMayChangeSettings() {
        for (enabled in listOf(true,false)) for (selected in listOf(null,"one","two")) {
            for (usb in listOf(true,false)) for (online in listOf(true,false)) {
                assertEquals(enabled && selected == "one" && !usb && online,
                    shouldDisableWireless(enabled,selected,"one",usb,online))
            }
        }
    }
}
