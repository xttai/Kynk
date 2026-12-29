package dev.rustinput.controller

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.os.Build
import okio.BufferedSource
import java.io.Closeable
import java.io.IOException
import java.nio.ByteBuffer

// scrcpy 4 raw output is 48 kHz, signed little-endian PCM16 stereo. Each packet
// holds up to 1024 sample frames. Keep one scratch buffer, never queue old audio.
private const val RATE = 48000
private const val BYTES_PER_FRAME = 4
private const val BLOCK_SIZE = 1024 * BYTES_PER_FRAME
private const val PCM_ID = 0x00726177

internal interface AudioOutput : Closeable {
    fun play(block: ByteBuffer)
}

// Both streams have their own IO worker. Preserve the unwritten tail during
// short bursts without letting a failed output block shutdown indefinitely.
internal inline fun AudioOutput.playFully(block: ByteBuffer, stopped: () -> Boolean = { false }) {
    play(block)
    if (!block.hasRemaining()) return
    val start = System.nanoTime()
    while (block.hasRemaining() && !stopped()) {
        if (System.nanoTime() - start >= 250_000_000L) throw IOException("Audio output stalled")
        Thread.sleep(2)
        if (!stopped()) play(block)
    }
}

internal class AudioReserve {
    var millis = 25
        private set
    private var previous = 0
    private var stable = 0

    // Sample every half second. Adapt the next start after an underrun,
    // without stopping, flushing or resizing an active stream.
    fun observe(underruns: Int): Boolean {
        val before = millis
        if (underruns > previous) {
            millis = minOf(50, millis + 5)
            stable = 0
        } else if (++stable >= 20) {
            millis = maxOf(25, millis - 5)
            stable = 0
        }
        previous = underruns
        return before != millis
    }
}

internal fun readAudio(source: BufferedSource, session: MirrorSession, open: () -> AudioOutput) {
    val codec = source.readInt()
    if (codec == 0 || codec == 1) {
        if (!session.stopped) session.onAudioUnavailable()
        return
    }
    require(codec == PCM_ID)
    val block = ByteBuffer.allocateDirect(BLOCK_SIZE)
    open().use { output ->
        while (!session.stopped) {
            source.skip(8) // timestamps and flags
            val length = source.readInt()
            require(length in BYTES_PER_FRAME..BLOCK_SIZE && length % BYTES_PER_FRAME == 0)
            source.readPacket(block,length)
            block.flip()
            if (!session.stopped) output.playFully(block) { session.stopped }
        }
    }
}

internal class RemoteAudio : AudioOutput {
    private val track: AudioTrack
    private val reserve = AudioReserve()
    private var written = 0
    private var adaptive = Build.VERSION.SDK_INT >= 31

    private fun setThreshold() {
        if (Build.VERSION.SDK_INT >= 31 && adaptive) {
            try {
                track.setStartThresholdInFrames(minOf(track.bufferSizeInFrames, reserve.millis * (RATE / 1000)))
            } catch (_: RuntimeException) {
                adaptive = false // Some output routes only support the system default.
            }
        }
    }

    init {
        val channels = AudioFormat.CHANNEL_OUT_STEREO
        val encoding = AudioFormat.ENCODING_PCM_16BIT
        val minBytes = AudioTrack.getMinBufferSize(RATE,channels,encoding)
        check(minBytes > 0)
        track = AudioTrack.Builder()
            .setAudioAttributes(AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_UNKNOWN).build())
            .setAudioFormat(AudioFormat.Builder().setSampleRate(RATE)
                .setChannelMask(channels).setEncoding(encoding).build())
            .setBufferSizeInBytes(maxOf(minBytes, BLOCK_SIZE * 3))
            .setTransferMode(AudioTrack.MODE_STREAM)
            .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
            .build()
        try {
            setThreshold()
            track.play()
        } catch (error: Exception) {
            track.release()
            throw error
        }
    }

    override fun play(block: ByteBuffer) {
        val bytes = track.write(block,block.remaining(),AudioTrack.WRITE_NON_BLOCKING)
        check(bytes >= 0)
        if (adaptive) {
            written += bytes
            if (written >= RATE * BYTES_PER_FRAME / 2) {
                written = 0
                if (reserve.observe(track.underrunCount)) setThreshold()
            }
        }
    }

    override fun close() {
        try {
            track.pause()
            track.flush()
        } finally {
            track.release()
        }
    }
}
