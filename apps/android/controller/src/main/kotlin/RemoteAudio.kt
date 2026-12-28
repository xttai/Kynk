package dev.rustinput.controller

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import okio.BufferedSource
import java.io.Closeable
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
            if (!session.stopped) output.play(block)
        }
    }
}

internal class RemoteAudio : AudioOutput {
    private val track: AudioTrack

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
        try { track.play() } catch (error: Exception) {
            track.release()
            throw error
        }
    }

    override fun play(block: ByteBuffer) {
        // Do not hold up the shared ADB transport when Wi-Fi delivers a burst.
        // Drop the excess if the playback buffer is full.
        check(track.write(block,block.remaining(),AudioTrack.WRITE_NON_BLOCKING) >= 0)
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
