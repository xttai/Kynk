package dev.rustinput.controller

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// Never reconnect to a remembered address for a system setting. Limit the change
// to the selected live wireless transport and to an explicit app exit.
internal fun shouldDisableWireless(
    enabled: Boolean, selected: String?, key: String, usb: Boolean, online: Boolean
) = enabled && selected == key && !usb && online

internal enum class ExitResult { SKIPPED, REQUESTED, UNCONFIRMED }

internal suspend fun Target.disableWirelessOnExit(): ExitResult = coroutineScope {
    // Closing wireless debugging can tear down this very connection before its reply.
    val timeout = launch(Dispatchers.IO) {
        delay(2000)
        runCatching { adb.close() }
    }
    try {
        withContext(Dispatchers.IO) {
            val state = adb.shell("settings get global adb_wifi_enabled")
            when {
                state.exitCode != 0 -> ExitResult.UNCONFIRMED
                state.output.trim() == "0" -> ExitResult.SKIPPED
                state.output.trim() != "1" -> ExitResult.UNCONFIRMED
                else -> {
                    val result = adb.shell("settings put global adb_wifi_enabled 0")
                    if (result.exitCode == 0 && result.output.isBlank()) ExitResult.REQUESTED
                    else ExitResult.UNCONFIRMED
                }
            }
        }
    } catch (_: Exception) {
        ExitResult.UNCONFIRMED
    } finally {
        timeout.cancel()
    }
}
