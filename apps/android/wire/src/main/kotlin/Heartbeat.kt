package dev.rustinput.wire

import java.nio.ByteBuffer

object Heartbeat {
    const val VERSION = 1
    const val PING = 1
    const val PONG = 2
    const val WIRELESS_PING = 10
    const val RESYNC = 11
    private const val MAGIC = 0x52494e50
    private val crcTable = IntArray(256) { byte ->
        var value = byte
        repeat(8) {
            value = (value ushr 1) xor (if (value and 1 == 1) 0x82f63b78.toInt() else 0)
        }
        value
    }

    private fun checksum(frame: ByteArray, data: ByteArray): Int {
        var crc = -1
        for (i in 0 until 28) crc = (crc ushr 8) xor crcTable[(crc xor frame[i].toInt()) and 255]
        for (byte in data) crc = (crc ushr 8) xor crcTable[(crc xor byte.toInt()) and 255]
        return crc.inv()
    }

    // The input reader supplies a reusable big-endian view of exactly one
    // header and handles the allowed type / payload combinations.
    fun validate(buffer: ByteBuffer, session: Long, seq: Long, data: ByteArray) {
        require(session != 0L && seq != 0L)
        require(buffer.getInt(0) == MAGIC && buffer.get(4).toInt() == VERSION)
        require(buffer.get(5).toInt() == 0 && buffer.get(7).toInt() == 0)
        require(buffer.getLong(8) == session && buffer.getLong(16) == seq)
        require(buffer.getInt(24) == data.size && buffer.getInt(28) == checksum(buffer.array(), data))
    }

    fun encode(kind: Int, session: Long, seq: Long): ByteArray {
        require(kind == PING || kind == PONG || kind == RESYNC)
        return header(kind,session,seq,byteArrayOf())
    }

    fun header(kind: Int, session: Long, seq: Long, data: ByteArray): ByteArray {
        require(session != 0L && seq != 0L)
        val buf = ByteBuffer.allocate(32)
        buf.putInt(MAGIC).put(VERSION.toByte()).put(0).put(kind.toByte()).put(0)
        buf.putLong(session).putLong(seq).putInt(data.size)
        buf.putInt(checksum(buf.array(),data))
        return buf.array()
    }

    fun parse(frame: ByteArray, session: Long, seq: Long): Int {
        require(frame.size == 32)
        val kind = frame[6].toInt()
        require(frame.contentEquals(encode(kind, session, seq)))
        return kind
    }
}
