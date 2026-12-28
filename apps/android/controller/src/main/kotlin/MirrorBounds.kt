package dev.rustinput.controller

import kotlin.math.roundToInt

internal data class MirrorBounds(
    val side: Boolean, val barWidth: Int, val barHeight: Int,
    val draw: VideoSize, val x: Int, val y: Int
)

// The input area excludes the system's gesture insets. Use letterbox space first.
internal fun mirrorBounds(w: Int, h: Int, density: Float, video: VideoSize?): MirrorBounds {
    fun dp(n: Int) = (density*n).roundToInt()
    val side = w > h && h >= dp(344)
    val barWidth = minOf(if (side) dp(76) else dp(400), (w-dp(12)).coerceAtLeast(1))
    val barHeight = minOf(if (side) dp(400) else dp(70), (h-dp(12)).coerceAtLeast(1))
    val width = if (side) (w - barWidth - dp(20)).coerceAtLeast(1) else w
    val height = if (side) h else (h - barHeight - dp(16)).coerceAtLeast(1)
    val draw = video?.fit(width,height) ?: VideoSize(width,height)
    return MirrorBounds(side, barWidth, barHeight, draw,
        minOf((w-draw.width)/2,width-draw.width), minOf((h-draw.height)/2,height-draw.height))
}
