package dev.rustinput.controller

import java.io.Closeable
import java.io.EOFException
import okio.BufferedSource
import java.io.OutputStream
import java.nio.ByteBuffer
import java.util.concurrent.ArrayBlockingQueue

internal data class VideoSize(val width: Int, val height: Int) {
    init { require(width > 0 && height > 0) }

    fun fit(availableWidth: Int, availableHeight: Int): VideoSize {
        val scale = minOf(availableWidth.toDouble() / width, availableHeight.toDouble() / height)
        return VideoSize((width * scale).toInt().coerceAtLeast(1), (height * scale).toInt().coerceAtLeast(1))
    }
}

internal interface VideoOutput : Closeable {
    fun configure(size: VideoSize)
    fun frame(source: BufferedSource, length: Int, pts: Long, config: Boolean, keyFrame: Boolean)
}

// scrcpy 4.0 sends another session header (including dimensions) on screen rotation.
internal fun readVideo(input: BufferedSource, output: VideoOutput, stopped: () -> Boolean) {
    require(input.readInt() == 0x68323634) // h264
    var configured = false
    while (!stopped()) {
        val first = input.readInt()
        val second = input.readInt()
        val length = input.readInt()
        if (first < 0) {
            require(second <= 4096 && length <= 4096)
            output.configure(VideoSize(second, length))
            configured = true
            continue
        }
        require(configured && length in 1..MAX_PACKET)
        val pts = ((first.toLong() and 0x1fffffff) shl 32) or (second.toLong() and 0xffffffffL)
        if (!stopped()) output.frame(input, length, pts, first and 0x40000000 != 0, first and 0x20000000 != 0)
    }
}

// Read into the codec's own buffer. No intermediate full-frame array or second copy.
internal fun BufferedSource.readPacket(target: ByteBuffer, length: Int) {
    require(length in 1..target.capacity())
    target.clear()
    target.limit(length)
    while (target.hasRemaining()) {
        if (read(target) <= 0) throw EOFException()
    }
}

internal sealed interface ControlInput {
    fun writeTo(buffer: ByteBuffer)
    fun encode(): ByteArray {
        val bytes = ByteBuffer.allocate(32)
        writeTo(bytes)
        return bytes.array().copyOf(bytes.position())
    }
}

private object EndInput : ControlInput {
    override fun writeTo(buffer: ByteBuffer) = error("End of queue")
}

internal enum class DisplayPower : ControlInput {
    OFF, ON;
    override fun writeTo(buffer: ByteBuffer) {
        buffer.put(10).put(if (this == ON) 1 else 0)
    }
}

// A single queue entry holds both halves of a scrcpy INJECT_KEYCODE press.
internal enum class RemoteKey(private val code: Int) : ControlInput {
    BACK(4), HOME(3), RECENTS(187), WAKE(224);

    override fun writeTo(buffer: ByteBuffer) {
        for (action in 0..1) buffer.put(0).put(action.toByte()).putInt(code).putInt(0).putInt(0)
    }
}

internal data class Touch(val id: Int, val action: Int, val x: Int, val y: Int, val size: VideoSize) : ControlInput {
    override fun writeTo(buffer: ByteBuffer) {
        require(id >= 0 && action in 0..2 && x in 0 until size.width && y in 0 until size.height)
        buffer.put(2).put(action.toByte()).putLong(id.toLong())
            .putInt(x).putInt(y).putShort(size.width.toShort()).putShort(size.height.toShort())
            .putShort(if (action == UP) 0 else -1).putInt(0).putInt(0)
    }

    companion object { const val DOWN = 0; const val UP = 1; const val MOVE = 2 }
}

// Coordinates are relative to the drawn rectangle, never the surrounding letterbox.
internal class Fingers(private val send: (Touch) -> Unit) {
    private val held = linkedMapOf<Int, Touch>()
    fun update(id: Int, action: Int, x: Float, y: Float, width: Int, height: Int, size: VideoSize) {
        if (width <= 0 || height <= 0 || id < 0 || !x.isFinite() || !y.isFinite()) return
        if (action == Touch.DOWN) {
            if (id in held || held.size >= 10 || x < 0 || y < 0 || x >= width || y >= height) return
        } else if (id !in held) return
        val point = Touch(id, action, (x * size.width / width).toInt().coerceIn(0, size.width - 1),
            (y * size.height / height).toInt().coerceIn(0, size.height - 1), size)
        if (held[id] == point) return
        if (action == Touch.UP) held.remove(id) else held[id] = point
        send(point)
    }

    fun cancel() {
        held.values.toList().asReversed().forEach { send(it.copy(action = Touch.UP)) }
        held.clear()
    }
}

internal class MirrorSession(val options: StreamOptions = StreamOptions()) {
    private val queue = ArrayBlockingQueue<ControlInput>(128)
    @Volatile var stopped = false
        private set
    @Volatile var failed = false
        private set
    @Volatile var rendered = false
    @Volatile var writingSince = 0L
        private set
    @Volatile var waitingSince = System.nanoTime()
    @Volatile var onTouchDenied: () -> Unit = {}
    @Volatile var onAudioUnavailable: () -> Unit = {}

    @Volatile var onPowerChanged: (Boolean) -> Unit = {}
    @Volatile var onPowerError: () -> Unit = {}
    @Volatile private var firstFrame = true
    val shouldLock get() = options.lockAfterControl && !firstFrame
    @Volatile var lockUnconfirmed = false

    fun frameRendered() {
        rendered = true
        if (firstFrame) {
            firstFrame = false
            if (options.screenOff) offer(DisplayPower.OFF)
        }
    }

    @Synchronized fun stop() {
        if (stopped) return
        stopped = true
        queue.clear()
        queue.offer(EndInput)
    }

    @Synchronized fun fail() {
        if (!stopped) {
            failed = true
            stop()
        }
    }

    fun offer(input: ControlInput) {
        if (!stopped && !queue.offer(input)) fail()
    }

    fun writeInputs(output: OutputStream) {
        val held = linkedMapOf<Int, Touch>()
        val buffer = ByteBuffer.allocate(16 * 32)
        var screenOff = false
        fun flush() {
            if (buffer.position() > 0) {
                output.write(buffer.array(),0,buffer.position())
                output.flush()
                buffer.clear()
            }
        }
        try {
            while (!stopped) {
                var next: ControlInput? = queue.take()
                if (stopped || next === EndInput) break
                writingSince = System.nanoTime()
                var count = 0
                while (next != null && next !== EndInput && !stopped) {
                    if (next is Touch) {
                        if (next.action == Touch.UP) held.remove(next.id) else held[next.id] = next
                    }
                    if (next == RemoteKey.WAKE && screenOff) {
                        DisplayPower.ON.writeTo(buffer)
                        screenOff = false
                    } else if (next is DisplayPower) {
                        screenOff = next == DisplayPower.OFF
                    }
                    next.writeTo(buffer)
                    if (++count == 16) break
                    next = queue.poll()
                }
                flush()
                writingSince = 0L
            }
            // Only release contacts that reached the transport. scrcpy's cleanup process
            // also restores display power if the connection disappears unexpectedly.
            if (screenOff) DisplayPower.ON.writeTo(buffer)
            for (point in held.values.toList().asReversed()) point.copy(action = Touch.UP).writeTo(buffer)
            flush()
        } finally {
            writingSince = 0L
        }
    }
}
