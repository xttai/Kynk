package dev.rustinput.controller

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbManager
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import java.net.Inet4Address

internal suspend fun Context.requestAccess(manager: UsbManager, device: UsbDevice) {
    if (manager.hasPermission(device)) return
    val action = "$packageName.USB_PERMISSION"
    val response = CompletableDeferred<Unit>()
    val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == action) response.complete(Unit)
        }
    }
    val permission = PendingIntent.getBroadcast(this, device.deviceId, Intent(action).setPackage(packageName),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_ONE_SHOT)
    if (Build.VERSION.SDK_INT >= 33) registerReceiver(receiver, IntentFilter(action), Context.RECEIVER_NOT_EXPORTED)
    else registerReceiver(receiver, IntentFilter(action))
    try {
        manager.requestPermission(device, permission)
        withTimeout(30000) { response.await() }
        check(manager.hasPermission(device))
    } finally {
        unregisterReceiver(receiver)
        permission.cancel()
    }
}

@Suppress("DEPRECATION")
internal suspend fun Context.discover(): JSONArray = coroutineScope {
    val manager = getSystemService(NsdManager::class.java)
    val incoming = Channel<Pair<String, NsdServiceInfo>>(32)
    val found = linkedSetOf<Pair<String, String>>()
    val listeners = listOf("pair" to "_adb-tls-pairing._tcp", "connect" to "_adb-tls-connect._tcp")
        .map { (kind, type) ->
            val listener = object : NsdManager.DiscoveryListener {
                override fun onServiceFound(service: NsdServiceInfo) { incoming.trySend(kind to service) }
                override fun onServiceLost(service: NsdServiceInfo) {}
                override fun onDiscoveryStarted(serviceType: String) {}
                override fun onDiscoveryStopped(serviceType: String) {}
                override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {}
                override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {}
            }
            runCatching { manager.discoverServices(type, NsdManager.PROTOCOL_DNS_SD, listener) }
            listener
        }
    // Android 11 allows a single outstanding resolution.
    val worker = launch(Dispatchers.IO) {
        for ((kind, info) in incoming) {
            val response = CompletableDeferred<NsdServiceInfo?>()
            val resolver = object : NsdManager.ResolveListener {
                override fun onResolveFailed(service: NsdServiceInfo, code: Int) { response.complete(null) }
                override fun onServiceResolved(service: NsdServiceInfo) { response.complete(service) }
            }
            if (runCatching { manager.resolveService(info, resolver) }.isFailure) continue
            val service = withTimeoutOrNull(800) { response.await() } ?: continue
            val host = service.host as? Inet4Address ?: continue
            val address = "${host.hostAddress}:${service.port}"
            if (runCatching { Endpoint.parse(address).requireRemote() }.isSuccess) {
                found.add(kind to address)
            }
        }
    }
    try {
        delay(2400)
        worker.cancel()
        worker.join()
        JSONArray().apply { for ((kind, address) in found) put(JSONArray().put(kind).put(address)) }
    } finally {
        worker.cancel()
        incoming.close()
        listeners.forEach { runCatching { manager.stopServiceDiscovery(it) } }
    }
}
