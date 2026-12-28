package dev.rustinput.controller

import org.junit.Assert.*
import org.junit.Test
import java.io.*
import java.net.Socket
import java.nio.ByteBuffer
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit

class PcStreamTest {
    private class Player : AudioOutput {
        val data = ByteArrayOutputStream()
        var closed = false
        override fun play(block: ByteBuffer) {
            while (block.hasRemaining()) data.write(block.get().toInt())
        }
        override fun close() { closed = true }
    }

    @Test(timeout = 6000) fun localReceiverChecksBothProofsAndPlaysOnlyCompletePcm() {
        PcStream().use { channel ->
            val (version,port,client,server) = channel.ticket.split(':')
            assertEquals("kynk1", version)
            assertNotEquals(client,server)
            val player = Player()
            var ready = false
            val job = CompletableFuture.runAsync { channel.receive({ ready = true }) { player } }
            Socket("127.0.0.1", port.toInt()).use { socket ->
                socket.soTimeout = 3000
                val input = DataInputStream(socket.getInputStream())
                val output = DataOutputStream(socket.getOutputStream())
                output.writeBytes(client)
                assertEquals(server, String(input.readNBytes(32)))
                output.writeShort(0)
                assertEquals(1,input.read())
                for (size in listOf(4096,1664,4)) {
                    output.writeShort(size)
                    output.write(9)
                    output.write(ByteArray(size-1) { 9 })
                    assertEquals(1,input.read())
                }
                output.writeShort(65535)
            }
            job.get(3,TimeUnit.SECONDS)
            assertTrue(ready)
            assertTrue(player.closed)
            assertArrayEquals(ByteArray(5764) { 9 }, player.data.toByteArray())
        }
    }

    @Test(timeout = 6000) fun invalidProofNeverOpensPlayback() {
        PcStream().use { channel ->
            val job = CompletableFuture.runAsync {
                assertThrows(IllegalArgumentException::class.java) {
                    channel.receive({ fail() }) { error("No player") }
                }
            }
            Socket("127.0.0.1",channel.ticket.split(':')[1].toInt()).use {
                it.getOutputStream().write(ByteArray(32))
            }
            job.get(3, TimeUnit.SECONDS)
        }
    }

    @Test fun oversizedMisalignedOrTruncatedPacketsNeverPlay() {
        val player = Player()
        for (size in listOf(4097,8192,3,2,4)) {
            val invalid = byteArrayOf((size shr 8).toByte(),size.toByte(),1)
            val input = DataInputStream(invalid.inputStream())
            val ack = ByteArrayOutputStream()
            assertThrows(if (size==4) EOFException::class.java else IllegalArgumentException::class.java) {
                readPcAudio(input,ack,player)
            }
            assertEquals(0,ack.size())
        }
        assertEquals(0,player.data.size())
    }

    @Test fun waitForAllSamplesBeforeAcknowledgingShortWrites() {
        val data = ByteArrayOutputStream()
        val ack = ByteArrayOutputStream()
        var calls = 0
        val player = object : AudioOutput {
            override fun play(block: ByteBuffer) {
                assertEquals(0, ack.size())
                if (++calls == 2) return // playback buffer temporarily full
                repeat(4) { data.write(block.get().toInt()) }
            }
            override fun close() {}
        }
        val pcm = byteArrayOf(1,2,3,4,5,6,7,8)
        val input = byteArrayOf(0,8) + pcm + byteArrayOf(-1,-1)
        readPcAudio(DataInputStream(input.inputStream()),ack,player)
        assertArrayEquals(pcm,data.toByteArray())
        assertArrayEquals(byteArrayOf(1),ack.toByteArray())
        assertEquals(3,calls)
    }

    @Test(timeout = 3000) fun stalledOutputEndsPlaybackWithoutAcknowledging() {
        val player = object : AudioOutput {
            override fun play(block: ByteBuffer) {}
            override fun close() {}
        }
        val ack = ByteArrayOutputStream()
        val input = byteArrayOf(0,4,1,2,3,4,-1,-1)
        assertThrows(IOException::class.java) {
            readPcAudio(DataInputStream(input.inputStream()),ack,player)
        }
        assertEquals(0,ack.size())
    }

    @Test(timeout = 6000) fun disconnectReleasesPlaybackAndRequiresANewListener() {
        PcStream().use { channel ->
            val (_,port,client,server) = channel.ticket.split(':')
            val player = Player()
            val job = CompletableFuture.runAsync {
                assertThrows(EOFException::class.java) { channel.receive({}) { player } }
            }
            Socket("127.0.0.1",port.toInt()).use { socket ->
                socket.soTimeout = 3000
                socket.getOutputStream().write(client.toByteArray())
                assertEquals(server,String(socket.getInputStream().readNBytes(32)))
            }
            job.get(3,TimeUnit.SECONDS)
            assertTrue(player.closed)
            assertThrows(IOException::class.java) { channel.receive({ fail() }) { error("No reconnect") } }
        }
    }
}
