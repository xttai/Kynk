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

// Some Xiaomi builds ignore several keys while opening the panel. Observe the
// first burst as a unit. Reversing, releasing control or disconnecting cancels it.
internal class AdjustmentGuard(
    private val read: (Int) -> Level?,
    private val schedule: (Long, () -> Unit) -> Unit,
    private val now: () -> Long = { TimeUnit.NANOSECONDS.toMillis(System.nanoTime()) }
) {
    private companion object {
        const val BURST_MS = 500L
        const val FIRST_READ_MS = 160L
        // The panel can still swallow the first volume or brightness key at 320 ms.
        const val RETRY_MS = 640L
        const val EXPIRE_MS = 900L
    }

    private class Pending(val action: Int, var lastTap: Long)
    @Volatile private var pending: Pending? = null
    private var lastVolume: Long? = null
    private var lastBrightness: Long? = null
    private var brightnessDirection = 0

    @Synchronized fun cancel() {
        pending = null
        brightnessDirection = 0
    }

    private fun sample(action: Int): Level? =
        try { read(action) } catch (_: Exception) { null }

    // Called only by the socket reader. Repeats and rapid taps stay on the fast path.
    fun press(action: Int, tap: () -> Boolean) {
        val start = now()
        val previous = if (action <= 6) lastVolume else lastBrightness
        if (action <= 6) lastVolume = start else lastBrightness = start
        synchronized(this) {
            // F7 followed quickly by F8 starts a new brightness step. The
            // previous direction's retry must not fire after the reversal.
            val changed = action >= 7 && brightnessDirection != action
            if (action >= 7) brightnessDirection = action
            val isolated = changed || previous == null || start - previous >= BURST_MS
            val current = pending
            if (!isolated && current?.action == action) {
                // Serialize with the optional retry. Never sample each repeat.
                current.lastTap = start
                if (!tap()) pending = null
                return
            }
            pending = null
            if (!isolated) {
                tap()
                return
            }
        }
        val before = sample(action)
        if (!tap() || before == null || !before.canMove(action)) return

        val ticket = Pending(action, start)
        pending = ticket
        fun active() = pending === ticket && now() - start < EXPIRE_MS
        // Never hold the lock during a system service call. Revalidate ownership
        // before scheduling or sending so release can safely close the HID device.
        fun verify(next: () -> Unit) {
            if (!active()) return
            val unchanged = sample(action) == before
            synchronized(this) {
                if (!active()) return
                if (unchanged) next() else pending = null
            }
        }
        fun retry() {
            verify {
                pending = null
                // A held key is already producing reports. Don't race a recent
                // one or replay missed steps when a delayed read completes.
                if (now() - ticket.lastTap >= FIRST_READ_MS) tap()
            }
        }
        schedule(FIRST_READ_MS) {
            verify { schedule(RETRY_MS - FIRST_READ_MS, ::retry) }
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
