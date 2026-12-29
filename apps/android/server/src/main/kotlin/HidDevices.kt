package dev.rustinput.server

import android.os.Build
import android.view.InputDevice
import java.io.IOException
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

internal class HidDevices : InputDevices {
    private val opened = mutableListOf<Hid>()
    private val mouse: Hid
    private val keyboard: Hid
    private val nav: Hid?
    private val wake: Hid?
    private val panel = QuickSettings()
    private val checks = Executors.newSingleThreadScheduledExecutor { task ->
        Thread(task, "Kynk level check").apply { isDaemon = true }
    }
    private val guard: AdjustmentGuard?

    init {
        try {
            mouse = open("Kynk Mouse", Reports.MOUSE, 1, 7)
            keyboard = open("Kynk Keyboard", Reports.KEYBOARD, 2, 8)
            nav = optional("Kynk Navigation", Reports.NAVIGATION, 3)
            wake = optional("Kynk Wake", Reports.WAKE, 4)
            guard = if (nav != null && Build.MANUFACTURER.equals("Xiaomi", true)) {
                AdjustmentGuard(AndroidLevels()::read, { delay, task ->
                    checks.schedule({ task() }, delay, TimeUnit.MILLISECONDS)
                })
            } else null
            awaitRegistration()
        } catch (failure: Throwable) {
            checks.shutdownNow()
            closeDevices()
            throw failure
        }
    }

    private fun open(name: String, descriptor: String, product: Int, size: Int) =
        Hid(name, descriptor, product, size).also { opened.add(it) }

    private fun optional(name: String, descriptor: String, product: Int) = try {
        open(name, descriptor, product, 1)
    } catch (_: IOException) { null }
      catch (_: SecurityException) { null }

    // The first reports (including Wake) must wait for Android's input reader.
    // Keep the old 450 ms grace period on systems without input enumeration.
    @Suppress("DEPRECATION")
    private fun awaitRegistration() {
        val until = System.nanoTime() + 450_000_000L
        val pending = opened.mapTo(mutableSetOf()) { it.name }
        try {
            while (System.nanoTime() < until) {
                for (id in InputDevice.getDeviceIds()) {
                    InputDevice.getDevice(id)?.let { pending.remove(it.name) }
                }
                if (pending.isEmpty()) return
                Thread.sleep(10)
            }
        } catch (_: RuntimeException) {
            TimeUnit.NANOSECONDS.sleep(until - System.nanoTime())
        }
    }

    override fun report(kind: Int, data: ByteArray) {
        when (kind) {
            3 -> mouse.send(data)
            4 -> keyboard.send(data)
            6 -> Server.control(data[0].toInt(), nav?.let { it::send }, guard, panel::toggle)
            7 -> if (wake != null) Server.navigate(1, wake::send)
            else -> error("Invalid input report")
        }
    }

    override fun scheduleRelease(delayNanos: Long, task: Runnable) {
        checks.schedule(task, delayNanos, TimeUnit.NANOSECONDS)
    }

    override fun close() {
        panel.release()
        guard?.cancel()
        checks.shutdownNow()
        closeDevices()
    }

    private fun closeDevices() {
        for (device in opened.asReversed()) {
            // Hid.close always closes its descriptor, even if the neutral
            // report fails. Still release every other device in that case.
            try { device.close() } catch (_: IOException) { }
        }
        opened.clear()
    }
}
