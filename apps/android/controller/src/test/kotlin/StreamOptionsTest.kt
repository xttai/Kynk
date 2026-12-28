package dev.rustinput.controller

import java.io.ByteArrayOutputStream
import java.io.EOFException
import java.nio.ByteBuffer
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import okio.Buffer
import org.junit.Assert.*
import org.junit.Test

class StreamOptionsTest {
    @Test fun presetAndCustomLimitsUseBitsPerSecond() {
        assertEquals("max_size=1600 max_fps=45 video_bit_rate=5000000", StreamOptions().arguments())
        assertEquals("max_size=1280 max_fps=30 video_bit_rate=3000000", StreamOptions(1280,30,3).arguments())
        assertEquals("max_size=3840 max_fps=120 video_bit_rate=32000000", StreamOptions(3840,120,32).arguments())
        assertThrows(IllegalArgumentException::class.java) { StreamOptions(maxSize=3841) }
        assertThrows(IllegalArgumentException::class.java) { StreamOptions(fps=-1) }
        assertThrows(IllegalArgumentException::class.java) { StreamOptions(fps=61) }
        assertThrows(IllegalArgumentException::class.java) { StreamOptions(mbps=0) }
        assertThrows(IllegalArgumentException::class.java) { StreamOptions(mbps=33) }
    }

    @Test fun decoderUsesBoundedInputCapacity() {
        assertEquals(512*1024,VideoSize(360,800).inputCapacity())
        assertEquals(720*1600*3/2,VideoSize(720,1600).inputCapacity())
        assertEquals(720*1600*3/2,VideoSize(1599,719).inputCapacity())
        assertEquals(MAX_PACKET,VideoSize(3840,2160).inputCapacity())
    }

    @Test fun decoderReadsOnePacketIntoReusableDirectBuffer() {
        val buffer = ByteBuffer.allocateDirect(65536)
        val data = Buffer().write(ByteArray(32768)).writeByte(71).writeByte(13)
        data.readPacket(buffer,32769)
        assertEquals(32769,buffer.position())
        assertEquals(71,buffer[32768].toInt())
        assertEquals(1L,data.size)
        data.readPacket(buffer,1)
        assertEquals(13,buffer[0].toInt())
        assertThrows(IllegalArgumentException::class.java) { data.readPacket(buffer,65537) }
        assertThrows(EOFException::class.java) { data.readPacket(buffer,1) }
    }

    private fun drain(session: MirrorSession): ByteArray {
        val output = object : ByteArrayOutputStream() {
            override fun flush() { session.stop() }
        }
        session.writeInputs(output)
        return output.toByteArray()
    }

    @Test(timeout=2000) fun defaultLeavesScreenOnAndDoesNotTogglePower() {
        val session = MirrorSession()
        session.frameRendered()
        session.offer(RemoteKey.WAKE)
        assertArrayEquals(RemoteKey.WAKE.encode(),drain(session))
    }

    @Test(timeout=2000) fun autoOffWaitsForFirstFrameAndRestoresOnExit() {
        val session = MirrorSession(StreamOptions(screenOff=true))
        session.offer(RemoteKey.HOME)
        session.frameRendered()
        session.rendered = false
        session.frameRendered()
        assertArrayEquals(RemoteKey.HOME.encode()+byteArrayOf(10,0,10,1),drain(session))
    }

    @Test(timeout=2000) fun wakeRestoresDisplayBeforeSendingWakeKey() {
        val session = MirrorSession()
        session.offer(DisplayPower.OFF)
        session.offer(RemoteKey.WAKE)
        assertArrayEquals(byteArrayOf(10,0,10,1)+RemoteKey.WAKE.encode(),drain(session))
    }

    @Test(timeout=2000) fun stopReleasesIdleWriterWithoutPolling() {
        val session = MirrorSession()
        val output = ByteArrayOutputStream()
        val started = CountDownLatch(1)
        val writer = thread(isDaemon=true) {
            started.countDown()
            session.writeInputs(output)
        }
        assertTrue(started.await(1,TimeUnit.SECONDS))
        session.stop()
        writer.join(500)
        assertFalse(writer.isAlive)
        assertEquals(0,output.size())
    }
}
