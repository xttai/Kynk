package dev.rustinput.controller

import java.io.ByteArrayInputStream
import java.nio.ByteBuffer
import okio.BufferedSource
import okio.source
import okio.buffer
import java.io.EOFException
import okio.Buffer
import org.junit.Assert.*
import org.junit.Test

class MirrorTest {
    private val portrait = VideoSize(864,1920)
    private val landscape = VideoSize(1920,864)

    @Test fun fitPreservesAspectOnBothOrientations() {
        assertEquals(VideoSize(861,1914), portrait.fit(3200,1914))
        assertEquals(VideoSize(1080,486), landscape.fit(1080,2100))
        assertEquals(VideoSize(5120,2304), landscape.fit(5120,2400))
    }

    @Test fun touchControlWireFormat() {
        val point = Touch(3, Touch.MOVE, 270, 512, portrait)
        val expected = "0202 0000000000000003 0000010e 00000200 0360 0780 ffff 00000000 00000000"
        assertArrayEquals(expected.replace(" ","").chunked(2).map { it.toInt(16).toByte() }.toByteArray(), point.encode())
        val up = point.copy(action = Touch.UP).encode()
        assertEquals(0, up[22].toInt())
        assertEquals(0, up[23].toInt())
        assertThrows(IllegalArgumentException::class.java) { point.copy(x=864).encode() }
    }

    @Test fun touchRejectsBarsAndClampsDragsToLastPixel() {
        val sent = mutableListOf<Touch>()
        val fingers = Fingers { sent.add(it) }
        fun point(action:Int,x:Float,y:Float) = fingers.update(1,action,x,y,432,960,portrait)
        point(Touch.DOWN, -1f, 25f)
        point(Touch.DOWN, 432f, 32f)
        point(Touch.DOWN, 21f, Float.NaN)
        point(Touch.MOVE, 100f, 120f)
        assertTrue(sent.isEmpty())
        point(Touch.DOWN, 216f, 480f)
        point(Touch.MOVE, 400f, 518f)
        point(Touch.MOVE, 400f, 518f)
        point(Touch.UP, 445f, 1012f)
        assertEquals(listOf(Touch(1,0,432,960,portrait), Touch(1,2,800,1036,portrait),
            Touch(1,1,863,1919,portrait)), sent)
    }

    @Test fun independentPointersReleaseOnceOnCancel() {
        val sent = mutableListOf<Touch>()
        val fingers = Fingers { sent.add(it) }
        fun down(id:Int,x:Float) = fingers.update(id,Touch.DOWN,x,180f,960,432,landscape)
        down(5,250f)
        down(2,350f)
        fingers.update(5,Touch.MOVE,150f,180f,960,432,landscape)
        fingers.update(2,Touch.MOVE,450f,180f,960,432,landscape)
        fingers.cancel()
        fingers.cancel()
        assertEquals(listOf(5,2,5,2,2,5), sent.map { it.id })
        assertEquals(listOf(0,0,2,2,1,1), sent.map { it.action })
        assertEquals(listOf(500,700,300,900,900,300), sent.map { it.x })
    }

    private class Output: VideoOutput {
        val sizes = mutableListOf<VideoSize>()
        val frames = mutableListOf<List<Any>>()
        override fun configure(size: VideoSize) { sizes.add(size) }
        override fun close() {}
        override fun frame(source: BufferedSource, length: Int, pts: Long, config: Boolean, keyFrame: Boolean) {
            val bytes = ByteBuffer.allocate(length)
            source.readPacket(bytes,length)
            frames.add(listOf(bytes[length-1].toInt(),length,pts,config,keyFrame))
        }
    }

    @Test fun fragmentedStreamHandlesConfigLargeFrameAndRotation() {
        val pts = 0x3fedcba98L
        val bytes = Buffer().writeUtf8("h264").writeInt(Int.MIN_VALUE).writeInt(864).writeInt(1920)
            .writeLong(1L shl 62).writeInt(2).writeShort(1)
            .writeLong((1L shl 61) or pts).writeInt(65537).write(ByteArray(65536)).writeByte(7)
            .writeInt(Int.MIN_VALUE or 1).writeInt(1920).writeInt(864)
            .writeLong(600).writeInt(1).writeByte(4).readByteArray()
        val input = object : ByteArrayInputStream(bytes) {
            override fun read(b: ByteArray, off: Int, len: Int) = super.read(b,off,minOf(5,len))
        }
        val out = Output()
        readVideo(input.source().buffer(),out) { out.frames.size == 3 }
        assertEquals(listOf(portrait,landscape),out.sizes)
        assertEquals(listOf(1,2,0L,true,false),out.frames[0])
        assertEquals(listOf(7,65537,pts,false,true),out.frames[1])
        assertEquals(listOf(4,1,600L,false,false),out.frames[2])
    }

    @Test fun rejectsBadCodecDimensionsFrameSizesAndShortReads() {
        fun read(data:Buffer) = readVideo(data,Output()) { false }
        fun video() = Buffer().writeUtf8("h264")
        fun frame(len:Int) = video().writeInt(Int.MIN_VALUE).writeInt(864).writeInt(1920).writeLong(0).writeInt(len)
        assertThrows(IllegalArgumentException::class.java) { read(Buffer().writeUtf8("h265")) }
        assertThrows(IllegalArgumentException::class.java) { read(video().writeLong(1).writeInt(4)) }
        assertThrows(IllegalArgumentException::class.java) { read(video().writeInt(Int.MIN_VALUE).writeInt(9999).writeInt(1)) }
        for (len in listOf(-1,0,4194305)) assertThrows(IllegalArgumentException::class.java) { read(frame(len)) }
        assertThrows(EOFException::class.java) { read(frame(8).writeInt(2)) }
    }

    @Test fun lateDecoderFailureCannotChangeIntentionalStop() {
        val session = MirrorSession()
        session.stop()
        session.fail()
        assertFalse(session.failed)
        val stalled = MirrorSession()
        repeat(129) { stalled.offer(Touch(0,Touch.MOVE,it,300,portrait)) }
        assertTrue(stalled.failed && stalled.stopped)
    }

    @Test fun validatesTargetAddress() {
        assertEquals(Endpoint("192.0.2.1",4567),Endpoint.parse("192.0.2.1:4567"))
        for (address in listOf("127.0.0.1:5555","0.0.0.0:1","192.0.2.1:0","192.0.2.1:65536",
            "192.0.2.1:0044","192.0.2.1:42;id","host:8","192.0.2.256:5555")) {
            assertThrows(IllegalArgumentException::class.java) { Endpoint.parse(address) }
        }
    }
}
