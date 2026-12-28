package dev.rustinput.controller

// Accept only bounded, typed values before constructing an app_process argument.
internal data class StreamOptions(
    val maxSize: Int = 1600,
    val fps: Int = 45,
    val mbps: Int = 5,
    val screenOff: Boolean = false,
    val hostAudio: Boolean = true,
    val lockAfterControl: Boolean = true
) {
    init {
        require(maxSize in setOf(800,1024,1280,1600,1920,2560,3200,3840))
        require(fps in setOf(15,24,30,45,60,90,120))
        require(mbps in 1..32)
    }

    fun arguments() = "max_size=$maxSize max_fps=$fps video_bit_rate=${mbps*1_000_000}"
    fun audioArguments() = if (hostAudio) "audio=true audio_source=output audio_codec=raw" else "audio=false"
}

internal const val MAX_PACKET = 4 * 1024 * 1024

// Bound the initial decoder allocation by raw YUV420 frame size, including alignment.
internal fun VideoSize.inputCapacity(): Int =
    (((width+15) and -16) * ((height+15) and -16) * 3 / 2).coerceIn(512 * 1024, MAX_PACKET)
