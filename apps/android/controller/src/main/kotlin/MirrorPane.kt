package dev.rustinput.controller

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.graphics.SurfaceTexture
import android.view.*
import android.widget.FrameLayout
import android.widget.TextView
import android.widget.Toast
import kotlin.math.roundToInt

// Constructed only for a live session. The video has no single click target. A synthetic
// performClick() without coordinates could activate an unintended control on the remote screen.
@SuppressLint("ViewConstructor", "ClickableViewAccessibility")
internal class MirrorPane(
    context: Context,
    private val session: MirrorSession,
    name: String,
    english: Boolean,
    private val onSurface: (VideoOutput) -> Unit,
    stop: () -> Unit
) : FrameLayout(context), TextureView.SurfaceTextureListener {
    private val texture = TextureView(context)
    private val pending = TextView(context)
    private val fingers = Fingers(session::offer)
    private var size: VideoSize? = null
    private var started = false
    private fun dp(value: Int) = (resources.displayMetrics.density * value).roundToInt()

    private val toolbar = RemoteToolbar(context, english, { key ->
        fingers.cancel()
        session.offer(key)
    }, stop)
    private var layout: MirrorBounds? = null

    init {
        setBackgroundColor(Color.BLACK)
        keepScreenOn = true
        layoutDirection = LAYOUT_DIRECTION_LTR // Coordinates are always relative to the video’s top left.
        isClickable = true
        isMotionEventSplittingEnabled = false
        addView(texture, LayoutParams(-1,-1))
        pending.text = if (english) "Connecting to screen…" else "正在连接画面…"
        pending.gravity = Gravity.CENTER
        pending.setTextColor(Color.WHITE)
        pending.setBackgroundColor(Color.BLACK)
        addView(pending, LayoutParams(-1,-1))
        addView(toolbar, LayoutParams(-2,-2))
        val denied = TextView(context).apply {
            setBackgroundColor(0xee37271f.toInt())
            setTextColor(0xffffccab.toInt())
            setPadding(dp(16),dp(12),dp(16),dp(12))
            gravity = Gravity.CENTER
            text = if (english) "Touch blocked. On the other device, check Developer options → USB debugging (Security Settings). Restart it if necessary. Tap to dismiss."
                else "触控被拒绝。请在被控端检查「开发者选项 → USB 调试（安全设置）」，必要时重启被控端。轻触关闭提示。"
            visibility = GONE
            setOnClickListener { visibility = GONE }
        }
        addView(denied, LayoutParams(-1,-2, Gravity.TOP))
        session.onTouchDenied = { post { if (!session.stopped) denied.visibility = VISIBLE } }
        session.onAudioUnavailable = { post {
            if (!session.stopped) Toast.makeText(context,
                if (english) "Audio unavailable. Video and touch are still active."
                else "暂时无法在主控端播放声音，画面和触控仍可使用。", Toast.LENGTH_LONG).show()
        } }
        session.onPowerChanged = { on -> post { if (!session.stopped) toolbar.showPower(on) } }
        session.onPowerError = { post {
            if (!session.stopped) Toast.makeText(context,
                if (english) "Could not change the remote display. Check the device."
                else "无法切换被控端屏幕，请检查设备状态。", Toast.LENGTH_SHORT).show()
        } }
        texture.surfaceTextureListener = this
        texture.contentDescription = if (english) "Live screen of $name" else "$name 的实时画面"
        texture.setOnTouchListener { view, event -> touch(view, event) }
        setOnApplyWindowInsetsListener { _, insets ->
            val safe = insets.getInsetsIgnoringVisibility(WindowInsets.Type.displayCutout() or
                WindowInsets.Type.mandatorySystemGestures() or WindowInsets.Type.navigationBars())
            setPadding(safe.left, safe.top, safe.right, maxOf(safe.bottom,dp(18)))
            fit()
            insets
        }
        addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> fit() }
    }

    private fun fit() {
        val w = width - paddingLeft - paddingRight
        val h = height - paddingTop - paddingBottom
        if (w < 1 || h < 1) return
        val bounds = mirrorBounds(w, h, resources.displayMetrics.density, size)
        if (layout == bounds) return
        layout = bounds
        fingers.cancel()
        toolbar.arrange(bounds.side)
        toolbar.layoutParams = LayoutParams(bounds.barWidth,bounds.barHeight,
            if (bounds.side) Gravity.END or Gravity.CENTER_VERTICAL else Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL
        ).apply {
            if (bounds.side) marginEnd = dp(10) else bottomMargin = dp(8)
        }
        texture.layoutParams = LayoutParams(bounds.draw.width,bounds.draw.height,Gravity.TOP or Gravity.START).apply {
            marginStart = bounds.x
            topMargin = bounds.y
        }
    }

    fun cancelTouches() = fingers.cancel()

    private fun touch(view: View, event: MotionEvent): Boolean {
        val video = size ?: return true
        if (!session.rendered || session.stopped) return true
        fun point(index: Int, action: Int) {
            fingers.update(event.getPointerId(index), action, event.getX(index), event.getY(index),
                view.width, view.height, video)
        }
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> point(event.actionIndex, Touch.DOWN)
            MotionEvent.ACTION_MOVE -> for (i in 0 until event.pointerCount) point(i, Touch.MOVE)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> point(event.actionIndex, Touch.UP)
            MotionEvent.ACTION_CANCEL -> fingers.cancel()
        }
        return true
    }

    override fun onSurfaceTextureAvailable(surface: SurfaceTexture, w: Int, h: Int) {
        if (started || session.stopped) return
        started = true
        onSurface(VideoDecoder(Surface(surface), session) { next ->
            post {
                if (!session.stopped) {
                    fingers.cancel()
                    size = next
                    fit()
                    pending.visibility = if (next == null) VISIBLE else GONE
                }
            }
        })
    }

    override fun onSurfaceTextureSizeChanged(surface: SurfaceTexture, w: Int, h: Int) {}
    override fun onSurfaceTextureUpdated(surface: SurfaceTexture) {}
    override fun onSurfaceTextureDestroyed(surface: SurfaceTexture): Boolean {
        session.stop()
        return true
    }
}
