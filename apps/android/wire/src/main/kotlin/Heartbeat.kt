package dev.rustinput.wire

import java.nio.ByteBuffer

object Heartbeat {
    const val VERSION = 1
    const val PING = 1
    const val PONG = 2
    private const val MAGIC = 0x52494e50

    private fun checksum(frame: ByteArray, data: ByteArray): Int {
        var crc = -1
        repeat(28 + data.size) { pos ->
            crc = crc xor ((if (pos<28) frame[pos] else data[pos-28]).toInt() and 255)
            repeat(8) {
                crc = (crc ushr 1) xor (if (crc and 1 == 1) 0x82f63b78.toInt() else 0)
            }
        }
        return crc.inv()
    }

    fun encode(kind: Int, session: Long, seq: Long): ByteArray {
        require(kind == PING || kind == PONG)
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
