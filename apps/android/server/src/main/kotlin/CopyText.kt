package dev.rustinput.server

import android.content.ClipData
import android.content.ClipDescription
import android.os.IBinder
import java.io.DataInputStream
import java.io.DataOutputStream
import java.util.concurrent.atomic.AtomicLong

// Runs only in the authenticated ADB shell process. Never use an app UID here.
internal class CopyText {
    private val api = Class.forName("android.content.IClipboard")
    private val binder = Class.forName("android.os.ServiceManager")
        .getMethod("getService", String::class.java).invoke(null, "clipboard")
    private val service = Class.forName("android.content.IClipboard\$Stub")
        .getMethod("asInterface", IBinder::class.java).invoke(null, binder)
    private val methods = api.methods.associateBy { it.name }

    private fun call(name: String, clip: ClipData? = null): Any? {
        val method = methods.getValue(name)
        var packageName = true
        val args = method.parameterTypes.map { type ->
            when (type) {
                ClipData::class.java -> requireNotNull(clip)
                String::class.java -> if (packageName) {
                    packageName = false
                    "com.android.shell"
                } else null // attribution tag
                Int::class.javaPrimitiveType -> 0 // primary user and default display device
                else -> error("Unsupported clipboard interface")
            }
        }
        return method.invoke(service, *args.toTypedArray())
    }

    private fun description() = call("getPrimaryClipDescription") as? ClipDescription
    private fun sensitive(d: ClipDescription) =
        d.extras?.getBoolean("android.content.extra.IS_SENSITIVE", false) == true

    fun serve(input: DataInputStream, output: DataOutputStream, deadline: AtomicLong) {
        var stamp = description()?.timestamp
        output.writeByte(1)
        while (true) {
            val size = input.readInt()
            if (size == -1) return
            require(size in 0..LIMIT)
            deadline.set(System.nanoTime() + 5_000_000_000L)
            var reply = byteArrayOf()
            if (size > 0) {
                val text = ByteArray(size).also { input.readFully(it) }.decodeToString(throwOnInvalidSequence = true)
                require('\u0000' !in text)
                call("setPrimaryClip", ClipData.newPlainText("Kynk", text))
                stamp = description()?.timestamp
            } else {
                val d = description()
                if (d != null && d.timestamp != stamp && !sensitive(d) && d.hasMimeType("text/*")) {
                    val clip = call("getPrimaryClip") as? ClipData
                    if (clip != null && clip.itemCount == 1 && !sensitive(clip.description)) {
                        val text = clip.getItemAt(0).text?.toString()
                        if (text != null && valid(text)) reply = text.toByteArray()
                    }
                }
                stamp = d?.timestamp
            }
            output.writeInt(reply.size)
            output.write(reply)
        }
    }

    companion object {
        const val LIMIT = 256 * 1024
        fun valid(text: String) = text.isNotEmpty() && '\u0000' !in text && text.toByteArray().size <= LIMIT
    }
}
