package dev.rustinput.server

import android.os.IBinder
import java.util.concurrent.TimeUnit

internal data class Level(
    val value: Float,
    val min: Float,
    val max: Float,
    val otherStreams: List<Int> = emptyList()
) {
    fun canMove(action: Int): Boolean {
        if (!value.isFinite() || value !in min..max) return false
        // The display service can report 0.49975565 at a maximum of 0.49975574.
        return when (action) {
            5, 7 -> value - min > 0.00001f
            6, 8 -> max - value > 0.00001f
            else -> false
        }
    }
}

// Some Xiaomi builds accept the first key without changing the level. A new
// control, a release or a disconnect invalidates both delayed observations.
internal class AdjustmentGuard(
    private val read: (Int) -> Level?,
    private val schedule: (Long, () -> Unit) -> Unit,
    private val now: () -> Long = { TimeUnit.NANOSECONDS.toMillis(System.nanoTime()) }
) {
    private companion object {
        const val BURST_MS = 500L
        const val FIRST_READ_MS = 160L
        // Measured on Xiaomi: the brightness panel can still ignore a key at 320 ms.
        const val VOLUME_RETRY_MS = 320L
        const val BRIGHTNESS_RETRY_MS = 640L
        const val EXPIRE_MS = 900L
    }

    @Volatile private var pending: Any? = null
    private var lastVolume: Long? = null
    private var lastBrightness: Long? = null

    @Synchronized fun cancel() {
        pending = null
    }

    private fun sample(action: Int): Level? =
        try { read(action) } catch (_: Exception) { null }

    // Called only by the socket reader. Repeats and rapid taps stay on the fast path.
    fun press(action: Int, tap: () -> Boolean) {
        cancel()
        val start = now()
        val previous = if (action <= 6) lastVolume else lastBrightness
        if (action <= 6) lastVolume = start else lastBrightness = start
        val isolated = previous == null || start - previous >= BURST_MS
        val before = if (isolated) sample(action) else null
        if (!tap() || before == null || !before.canMove(action)) return

        val ticket = Any()
        pending = ticket
        val retryAt = if (action >= 7) BRIGHTNESS_RETRY_MS else VOLUME_RETRY_MS
        fun active() = pending === ticket && now() - start < EXPIRE_MS
        // Never hold the lock during a system service call. Revalidate ownership
        // before scheduling or sending so release can safely close the HID device.
        fun verify(next: () -> Unit) {
            if (!active() || sample(action) != before) return
            synchronized(this) { if (active()) next() }
        }
        fun retry() {
            verify {
                pending = null
                tap()
            }
        }
        schedule(FIRST_READ_MS) {
            verify { schedule(retryAt - FIRST_READ_MS, ::retry) }
        }
    }
}

// Read through the shell's existing system services. No settings writes.
// Missing methods or denied reads leave the original single UHID tap intact.
internal class AndroidLevels {
    private class Service(name: String, type: String) {
        val api = Class.forName(type)
        private val binder = Class.forName("android.os.ServiceManager")
            .getMethod("getService", String::class.java).invoke(null, name)
        val remote = Class.forName(type + "\$Stub")
            .getMethod("asInterface", IBinder::class.java).invoke(null, binder)
        fun getter(name: String) = api.getMethod(name, Int::class.javaPrimitiveType)
    }

    private val audio by lazy { Service("audio", "android.media.IAudioService") }
    private val display by lazy { Service("display", "android.hardware.display.IDisplayManager") }

    fun read(action: Int): Level? {
        if (action == 7 || action == 8) {
            val info = display.getter("getBrightnessInfo").invoke(display.remote, 0) ?: return null
            fun field(name: String) = info.javaClass.getField(name).getFloat(info)
            return Level(field("brightness"), field("brightnessMinimum"), field("brightnessMaximum"))
        }
        val service = audio.remote
        val media = android.media.AudioManager.STREAM_MUSIC
        if (audio.api.getMethod("getMode").invoke(service) != 0 ||
            audio.getter("isStreamMute").invoke(service, media) == true) return null
        val volume = audio.getter("getStreamVolume")
        // A physical volume key can affect a different stream. Suppress a
        // second tap if any of the call, system, ring, alarm or notification levels moved.
        return Level(
            (volume.invoke(service, media) as Int).toFloat(),
            (audio.getter("getStreamMinVolume").invoke(service, media) as Int).toFloat(),
            (audio.getter("getStreamMaxVolume").invoke(service, media) as Int).toFloat(),
            listOf(0, 1, 2, 4, 5, 6).map { volume.invoke(service, it) as Int }
        )
    }
}
