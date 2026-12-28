package dev.rustinput.controller

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.content.res.ColorStateList
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView
import kotlin.math.roundToInt

// A floating toolbar inside the Activity. No overlay permission or service is needed.
@SuppressLint("ViewConstructor")
internal class RemoteToolbar(
    context: Context, private val english: Boolean, send: (ControlInput) -> Unit, stop: () -> Unit
) : LinearLayout(context) {
    private fun dp(n: Int) = (n * resources.displayMetrics.density).roundToInt()
    private lateinit var offButton: TextView
    private lateinit var wakeButton: TextView
    private val wakeLabel = if (english) "Wake\nscreen" else "锁屏时\n亮屏"
    private val moon = Path().apply {
        moveTo(7.5f, 2.5f)
        cubicTo(4f, 12f, -10f, 7.5f, -7.5f, -2f)
        quadTo(-6f, -7f, -1f, -7.5f)
        cubicTo(-4f, 0f, 3f, 4f, 7.5f, 2.5f)
        close()
    }

    init {
        gravity = Gravity.CENTER
        elevation = dp(6).toFloat()
        setPadding(dp(4),dp(4),dp(4),dp(4))
        background = GradientDrawable().apply {
            cornerRadius = dp(25).toFloat()
            setColor(0xf02b2b2d.toInt())
            setStroke(1, 0x40ffffff)
        }
        val labels = if (english) listOf("Back","Home","Recents","Screen off\nKeep control",wakeLabel,"Stop")
            else listOf("返回","桌面","最近应用","息屏\n继续控制",wakeLabel,"停止")
        val actions = listOf(RemoteKey.BACK, RemoteKey.HOME, RemoteKey.RECENTS, DisplayPower.OFF, RemoteKey.WAKE, null)
        actions.forEachIndexed { index, key ->
            val label = labels[index]
            val item = object : TextView(context) {
                private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                    style = Paint.Style.STROKE
                    strokeWidth = 1.9f
                    strokeCap = Paint.Cap.ROUND
                }

                override fun onDraw(canvas: Canvas) {
                    super.onDraw(canvas)
                    val scale = resources.displayMetrics.density
                    canvas.save()
                    canvas.translate(width/2f, (height-dp(26))/2f)
                    canvas.scale(scale, scale)
                    line.color = currentTextColor
                    when (key) {
                        RemoteKey.BACK -> {
                            canvas.drawLine(3f,-7f,-4f,0f,line)
                            canvas.drawLine(-4f,0f,3f,7f,line)
                        }
                        RemoteKey.HOME -> canvas.drawCircle(0f,0f,7f,line)
                        RemoteKey.RECENTS -> for (x in -6..6 step 6) canvas.drawLine(x.toFloat(),-6f,x.toFloat(),6f,line)
                        DisplayPower.OFF -> canvas.drawPath(moon,line)
                        RemoteKey.WAKE -> {
                            canvas.drawCircle(0f,0f,4.5f,line)
                            repeat(8) {
                                canvas.drawLine(0f,-8f,0f,-9.5f,line)
                                canvas.rotate(45f)
                            }
                        }
                        null -> {
                            line.style = Paint.Style.FILL
                            canvas.drawRoundRect(-6f,-6f,6f,6f,2f,2f,line)
                        }
                        else -> Unit
                    }
                    canvas.restore()
                }
            }.apply {
                text = label
                contentDescription = when (key) {
                    null -> if (english) "Stop control" else "停止控制"
                    DisplayPower.OFF -> if (english) "Screen off, keep controlling" else "息屏继续控制"
                    RemoteKey.WAKE -> if (english) "Wake locked screen" else "锁屏时亮屏"
                    else -> label
                }
                gravity = Gravity.CENTER
                setTextColor(if (key == null) 0xffff995d.toInt() else Color.WHITE)
                textSize = 11f
                includeFontPadding = false
                maxLines = 2
                setAutoSizeTextTypeUniformWithConfiguration(8,11,1,android.util.TypedValue.COMPLEX_UNIT_SP)
                setPadding(0,dp(24),0,dp(2))
                isFocusable = true
                background = RippleDrawable(ColorStateList.valueOf(0x44ffffff), null,
                    GradientDrawable().apply { cornerRadius = dp(18).toFloat(); setColor(Color.WHITE) })
                setOnClickListener { if (key == null) stop() else send(key) }
            }
            if (key == DisplayPower.OFF) offButton = item
            if (key == RemoteKey.WAKE) wakeButton = item
            addView(item)
        }
    }

    fun showPower(on: Boolean) {
        offButton.isSelected = !on
        offButton.setTextColor(if (on) Color.WHITE else 0xffff995d.toInt())
        wakeButton.text = if (on) wakeLabel else if (english) "Restore\nscreen" else "恢复亮屏"
        wakeButton.contentDescription = if (english) {
            if (on) "Wake locked screen" else "Restore screen"
        } else if (on) "锁屏时亮屏" else "恢复亮屏"
    }

    fun arrange(side: Boolean) {
        orientation = if (side) VERTICAL else HORIZONTAL
        for (i in 0 until childCount) {
            getChildAt(i).layoutParams = if (side) LayoutParams(-1,0,1f) else LayoutParams(0,-1,1f)
        }
    }
}
