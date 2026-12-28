package dev.rustinput.controller

import android.content.Context
import java.security.MessageDigest
import java.util.UUID

internal class DeviceMismatch : Exception()

// Only the most recent working wireless route is kept. USB addresses change on each attachment.
internal data class LastDevice(
    val address: String, val model: String, val manufacturer: String, val tag: String
) {
    fun accepts(peer: Target): Boolean = !peer.usb && peer.model == model &&
        peer.manufacturer == manufacturer && tag.isNotEmpty() && peer.tag == tag

    fun alternate(services: List<Pair<String,String>>): String? {
        val host = Endpoint.parse(address).host
        return services.asSequence().filter { it.first == "connect" }.map { it.second }
            .filter { runCatching { Endpoint.parse(it).host }.getOrNull() == host }
            .distinct().singleOrNull()?.takeIf { it != address }
    }
}

internal fun deviceTag(salt: String, value: String): String {
    if (salt.isEmpty() || value.isBlank() || value == "unknown" || value == "null") return ""
    return MessageDigest.getInstance("SHA-256").digest("$salt:$value".toByteArray())
        .joinToString("") { "%02x".format(it) }
}

internal class LastDeviceStore(context: Context) {
    private val prefs = context.getSharedPreferences("last-wireless", Context.MODE_PRIVATE)
    val enabled get() = prefs.getBoolean("remember",true)
    val salt: String
        get() = if (!enabled) "" else prefs.getString("salt",null) ?: UUID.randomUUID().toString().also {
            prefs.edit().putString("salt",it).apply()
        }

    fun setRemember(value: Boolean) {
        val update = prefs.edit()
        if (!value) update.clear()
        update.putBoolean("remember",value).apply()
    }

    fun clear() { prefs.edit().clear().putBoolean("remember",enabled).apply() }

    fun read(): LastDevice? {
        if (!enabled) return null
        val address = prefs.getString("address",null) ?: return null
        if (runCatching { Endpoint.parse(address) }.isFailure) return null
        return LastDevice(address, prefs.getString("model","").orEmpty(),
            prefs.getString("manufacturer","").orEmpty(), prefs.getString("tag","").orEmpty())
    }

    fun save(target: Target) {
        if (target.usb || !enabled) return
        prefs.edit().putString("address",target.address).putString("manufacturer",target.manufacturer)
            .putString("model",target.model).putString("tag",target.tag).apply()
    }
}
