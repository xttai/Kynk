package dev.rustinput.server

import dev.rustinput.wire.Heartbeat
import java.io.Closeable
import java.io.DataInputStream
import java.io.OutputStream
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicLong
import java.util.function.LongSupplier

internal interface InputDevices : Closeable {
    // Consume synchronously. The reader reuses this payload on the next frame.
    fun report(kind: Int, data: ByteArray)
    fun scheduleRelease(delayNanos: Long, task: Runnable)
}

private inline fun <T> withInputLock(link: WirelessInput?, action: () -> T): T =
    if (link == null) action() else synchronized(link, action)

// A transport can outlive many foreground sessions. Only a validated attach
// frame may open UHID. Neither a heartbeat nor a stray input report can do so.
internal fun serveInput(
    input: DataInputStream, output: OutputStream, session: Long,
    deadline: AtomicLong, wireless: Boolean = false,
    clock: LongSupplier = LongSupplier(System::nanoTime), attach: () -> InputDevices
) {
    val header = ByteArray(32)
    val buffer = ByteBuffer.wrap(header)
    val empty = ByteArray(0)
    val mouse = ByteArray(7)
    val keyboard = ByteArray(8)
    val navigation = ByteArray(1)
    val ack = ByteBuffer.allocate(8)
    val link = if (wireless) WirelessInput(clock, deadline) else null
    var seq = 1L
    var devices: InputDevices? = null
    try {
        while (true) {
            input.readFully(header)
            val kind = header[6].toInt()
            val data = when (kind) {
                1, 5, 7, 8, 9 -> empty
                Heartbeat.WIRELESS_PING -> {
                    require(link != null)
                    ack.array()
                }
                3 -> mouse
                4 -> keyboard
                6 -> navigation
                else -> error("Invalid type")
            }
            require(buffer.getInt(24) == data.size)
            if (data.isNotEmpty()) input.readFully(data)
            Heartbeat.validate(buffer, session, seq, data)
            // The socket read must remain outside the lock: local release
            // must work even when the other end stops sending mid-frame.
            withInputLock(link) {
                val now = clock.asLong
                deadline.set(now + 2_000_000_000L)
                link?.receive(kind, seq, ack.getLong(0), now, devices)
                when (kind) {
                    1 -> output.write(Heartbeat.encode(Heartbeat.PONG, session, seq))
                    Heartbeat.WIRELESS_PING -> {
                        val reply = if (link!!.paused) Heartbeat.RESYNC else Heartbeat.PONG
                        output.write(Heartbeat.encode(reply, session, seq))
                    }
                    5 -> return
                    8 -> {
                        val previous = devices
                        devices = null
                        previous?.close()
                    }
                    9 -> {
                        check(devices == null) { "Input already active" }
                        devices = attach()
                    }
                    else -> {
                        val target = checkNotNull(devices) { "Input not active" }
                        if (link?.paused != true) {
                            target.report(kind, data)
                            link?.sent(kind, data, target)
                        }
                    }
                }
                if (link?.canWait == true) deadline.set(now + RECOVERY_NANOS)
            }
            seq++
        }
    } finally {
        withInputLock(link) {
            link?.reset()
            devices?.close()
        }
    }
}

// ADB can deliver an entire backlog in one read. After a receive gap, only
// resume input when the PC echoes a reply sent *after* that gap.
private const val RELEASE_NANOS = 900_000_000L
private const val RECOVERY_NANOS = 6_000_000_000L

private class WirelessInput(private val clock: LongSupplier, private val deadline: AtomicLong) {
    private var previous = 0L
    private var tracking = false
    private var barrier = 0L
    private var lastProbe = 0L
    private var keys = false
    private var buttons = false
    private var scheduledFor: InputDevices? = null
    private var releasing = false
    val paused get() = barrier != 0L
    val canWait get() = tracking && !keys && !buttons

    fun reset() {
        scheduledFor = null
        tracking = false
        lastProbe = 0
        barrier = 0
        keys = false
        buttons = false
    }

    fun receive(kind: Int, seq: Long, ack: Long, now: Long, target: InputDevices?) {
        check(!releasing) { "Failed to release input" }
        if (kind == 8 || kind == 5) {
            reset()
            return
        }
        if (kind != 9 && !tracking && kind != Heartbeat.WIRELESS_PING) return
        val interrupted = tracking && now - previous >= RELEASE_NANOS
        previous = now
        tracking = true
        if (interrupted) {
            // The reader may win the race with the scheduled release.
            if (keys || buttons) releaseHeld(checkNotNull(target))
            barrier = seq
        }
        if (kind == Heartbeat.WIRELESS_PING) {
            require(ack in 0L..lastProbe)
            if (paused && ack >= barrier) barrier = 0
            lastProbe = seq
        }
    }

    fun sent(kind: Int, data: ByteArray, target: InputDevices) {
        when (kind) {
            3 -> buttons = data[0] != 0.toByte()
            4 -> keys = data.any { it != 0.toByte() }
        }
        if ((keys || buttons) && scheduledFor == null) {
            scheduledFor = target
            schedule(target, RELEASE_NANOS)
        }
    }

    // One check per attachment at a time. A healthy drag refreshes previous
    // without allocating a task for each movement. The independent hard
    // watchdog stays at two seconds until neutral reports actually succeed.
    private fun schedule(target: InputDevices, delay: Long) {
        target.scheduleRelease(delay) {
            synchronized(this) {
                if (scheduledFor !== target) return@synchronized
                if (keys || buttons) {
                    val remaining = RELEASE_NANOS - (clock.asLong - previous)
                    if (remaining > 0) {
                        schedule(target, remaining)
                        return@synchronized
                    }
                    releaseHeld(target)
                    deadline.set(previous + RECOVERY_NANOS)
                }
                scheduledFor = null
            }
        }
    }

    private fun releaseHeld(target: InputDevices) {
        releasing = true
        if (buttons) target.report(3, ByteArray(7))
        if (keys) target.report(4, ByteArray(8))
        keys = false
        buttons = false
        releasing = false
    }
}
