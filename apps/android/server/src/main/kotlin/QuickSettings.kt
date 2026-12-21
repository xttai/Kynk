package dev.rustinput.server

import java.io.File
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

internal class QuickSettings(
    private val visible: () -> Boolean? = ::readShade,
    private val command: (String) -> Boolean = ::statusBar
) {
    private var running = false
    private var pending = false
    private var session = 0L
    private var lastExpanded = false

    // Serialize presses off the input thread. Two extra toggles cancel each other.
    @Synchronized fun toggle() {
        pending = !pending
        if (running) return
        running = true
        thread(isDaemon = true, name = "Kynk Quick Settings") {
            while (true) {
                val current = synchronized(this) {
                    if (!pending) {
                        running = false
                        return@thread
                    }
                    pending = false
                    session
                }
                try {
                    val actual = try { visible() } catch (_: Exception) { null }
                    val expand = synchronized(this) {
                        if (session == current) !(actual ?: lastExpanded) else null
                    }
                    if (expand != null) {
                        val success = command(if (expand) "expand-settings" else "collapse")
                        if (success) synchronized(this) {
                            if (session == current) lastExpanded = expand
                        } else System.err.println("Quick Settings unavailable")
                    }
                } catch (_: Exception) {
                    System.err.println("Quick Settings unavailable")
                }
                // Wait for the window transition before reading a rapid second press.
                Thread.sleep(300)
            }
        }
    }

    @Synchronized fun release() {
        session++
        pending = false
        lastExpanded = false
    }
}

// Xiaomi's control center uses NotificationShade even when mQsExpanded is false.
// A heads-up notification can show the same window without taking focus.
internal fun shadeVisible(lines: Sequence<String>): Boolean? {
    var shade = false
    var focusable = true
    for (raw in lines) {
        val line = raw.trim()
        when {
            line.startsWith("Window #") -> {
                shade = line.endsWith(" NotificationShade}:")
                focusable = true
            }
            !shade -> continue
            line.startsWith("mDisplayId=") && line.substringBefore(' ') != "mDisplayId=0" -> shade = false
            line.startsWith("fl=") && "NOT_FOCUSABLE" in line -> focusable = false
            line == "isVisible=false" -> return false
            line == "isVisible=true" -> return focusable
        }
    }
    return null
}

private fun readShade(): Boolean? {
    val process = ProcessBuilder("/system/bin/dumpsys", "-t", "1", "window", "NotificationShade")
        .redirectError(File("/dev/null")).start()
    return try {
        process.outputStream.close()
        process.inputStream.bufferedReader().useLines(::shadeVisible)
    } finally {
        if (process.isAlive) process.destroyForcibly()
    }
}

private fun statusBar(action: String): Boolean {
    val process = ProcessBuilder("/system/bin/cmd", "statusbar", action)
        .redirectErrorStream(true).redirectOutput(File("/dev/null")).start()
    return try {
        process.outputStream.close()
        process.waitFor(1, TimeUnit.SECONDS) && process.exitValue() == 0
    } finally {
        if (process.isAlive) process.destroyForcibly()
    }
}
