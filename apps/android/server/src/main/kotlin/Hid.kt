package dev.rustinput.server

import java.io.Closeable
import java.io.FileOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder

internal object Reports {
    // Generic Desktop / System Control / System Wake Up. Never toggle power.
    const val WAKE = "05010980a101098315002501750195018102750795018103c0"
    // Consumer Control bits 0..7: Back, Home, Recents, Volume -/+, Brightness -/+, Mute.
    const val NAVIGATION = "050c0901a101150025010a24020a23020a9f02" +
        "09ea09e90970096f09e2750195088102c0"
    // 5 buttons, signed 16-bit relative axes, vertical wheel and consumer AC Pan.
    const val MOUSE = "05010902a1010901a10005091901290515002501950575018102950175038103" +
        "05010930093116018026ff7f75109502810609381581257f750895018106050c0a38028106c0c0"
    // Eight modifiers, reserved byte, six physical key slots.
    const val KEYBOARD = "05010906a101050719e029e715002501750195088102950175088103" +
        "95067508150025650507190029658100c0"
    fun create(name: String, descriptor: String, product: Int): ByteArray {
        val bytes = descriptor.chunked(2).map { it.toInt(16).toByte() }.toByteArray()
        val b = ByteBuffer.allocate(280 + bytes.size).order(ByteOrder.nativeOrder())
        b.putInt(11).put(name.toByteArray())
        b.position(132)
        b.put("rustinput:$product".toByteArray())
        b.position(260)
        b.putShort(bytes.size.toShort()).putShort(6).putInt(0).putInt(product).putInt(1).putInt(0)
        return b.put(bytes).array()
    }
}

internal class Hid(val name: String, descriptor: String, product: Int, val size: Int): Closeable {
    private val out = FileOutputStream("/dev/uhid")
    private val packet = ByteBuffer.allocate(6+size).order(ByteOrder.nativeOrder())
        .putInt(12).putShort(size.toShort()).array()

    init {
        try { out.write(Reports.create(name, descriptor, product)) }
        catch (e: Exception) { out.close(); throw e }
    }

    fun send(bytes: ByteArray) {
        require(bytes.size == size)
        bytes.copyInto(packet, 6)
        out.write(packet)
    }

    override fun close() {
        try { send(ByteArray(size)) } finally { out.close() }
    }
}
