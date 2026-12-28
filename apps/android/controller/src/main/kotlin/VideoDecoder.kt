package dev.rustinput.controller

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.os.Handler
import android.os.HandlerThread
import android.view.Surface
import java.nio.ByteBuffer
import okio.BufferedSource
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

// Decoder callbacks keep draining the last frame even when the remote display becomes static.
internal class VideoDecoder(
    private val surface: Surface,
    private val session: MirrorSession,
    private val display: (VideoSize?) -> Unit
) : VideoOutput {
    private val thread = HandlerThread("Kynk video").apply { start() }
    private val handler = Handler(thread.looper)
    private var available = LinkedBlockingQueue<Int>()
    @Volatile private var codec: MediaCodec? = null

    private fun reset() {
        val old = codec
        codec = null
        old?.release()
    }

    override fun configure(size: VideoSize) {
        reset()
        session.waitingSince = System.nanoTime()
        session.rendered = false
        display(null)
        val decoder = MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
        // A late callback from a previous orientation must never feed the new decoder.
        val buffers = LinkedBlockingQueue<Int>()
        available = buffers
        codec = decoder
        val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, size.width, size.height)
        format.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, size.inputCapacity())
        val caps = decoder.codecInfo.getCapabilitiesForType(MediaFormat.MIMETYPE_VIDEO_AVC)
        if (caps.isFeatureSupported(MediaCodecInfo.CodecCapabilities.FEATURE_LowLatency)) {
            format.setInteger(MediaFormat.KEY_LOW_LATENCY, 1)
        }
        decoder.setCallback(object : MediaCodec.Callback() {
            override fun onInputBufferAvailable(c: MediaCodec, index: Int) {
                if (c === codec && !session.stopped) buffers.offer(index)
            }

            override fun onOutputBufferAvailable(c: MediaCodec, index: Int, info: MediaCodec.BufferInfo) {
                if (c !== codec || session.stopped) return
                try { c.releaseOutputBuffer(index, true) }
                catch (_: IllegalStateException) { if (c === codec) session.fail() }
            }

            override fun onOutputFormatChanged(c: MediaCodec, format: MediaFormat) {}
            override fun onError(c: MediaCodec, error: MediaCodec.CodecException) {
                if (c === codec) session.fail()
            }
        }, handler)
        decoder.configure(format, surface, null, 0)
        decoder.setOnFrameRenderedListener({ c, _, _ ->
            if (c === codec && !session.stopped && !session.rendered) {
                // Stop per-frame callbacks once playback starts. Rotation may retire c concurrently.
                try { c.setOnFrameRenderedListener(null, null) }
                catch (_: IllegalStateException) { if (c === codec) session.fail() }
                if (c !== codec || session.stopped) return@setOnFrameRenderedListener
                session.frameRendered()
                display(size)
            }
        }, handler)
        decoder.start()
    }

    override fun frame(source: BufferedSource, length: Int, pts: Long, config: Boolean, keyFrame: Boolean) {
        val c = checkNotNull(codec)
        val index = available.poll(1500, TimeUnit.MILLISECONDS) ?: error("Decoder timeout")
        val input: ByteBuffer = checkNotNull(c.getInputBuffer(index))
        source.readPacket(input, length)
        if (session.stopped) return
        val flags = when {
            config -> MediaCodec.BUFFER_FLAG_CODEC_CONFIG
            keyFrame -> MediaCodec.BUFFER_FLAG_KEY_FRAME
            else -> 0
        }
        c.queueInputBuffer(index, 0, length, pts, flags)
    }

    override fun close() {
        try { reset() } finally {
            thread.quitSafely()
            surface.release()
        }
    }
}
