package dev.rustinput.controller

import android.content.Context
import android.hardware.usb.UsbManager
import com.flyfishxu.kadb.Kadb
import com.flyfishxu.kadb.cert.KadbCert
import com.flyfishxu.kadb.cert.OkioFilePrivateKeyStore
import com.flyfishxu.kadb.usb.KadbUsb
import kotlinx.coroutines.*
import okio.Path.Companion.toOkioPath
import org.json.JSONArray
import org.json.JSONObject

// Device selection, UI state and lifecycle transitions are serialized on the main thread.
// Blocking transport operations run on IO. Only an explicit start opens a mirror.
internal class Controller(
    private val context: Context,
    private val show: (MirrorSession, String, Boolean, (VideoOutput) -> Unit) -> Unit,
    private val dismiss: () -> Unit
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val usb = context.getSystemService(UsbManager::class.java)
    private val history = LastDeviceStore(context)
    private val preferences = context.getSharedPreferences("controller",Context.MODE_PRIVATE)
    private val disableOnExit get() = preferences.getBoolean("disableWirelessOnExit",false)
    private var exiting = false
    private var playback: Job? = null
    private val appVersion = context.packageManager.getPackageInfo(context.packageName, 0).versionName
    private val targets = linkedMapOf<String, Target>()
    private var selected: String? = null
    private var nextId = 1
    private var connecting = false
    private var notice: String? = null
    private var streaming = false
    private var discovery: Deferred<JSONArray>? = null
    private var pairing: Deferred<Unit>? = null
    private var active: MirrorSession? = null
    private var focused = false
    val controlling get() = active != null

    val busy get() = controlling || connecting || pairing?.isActive == true || exiting

    // Listening to PC audio and opening the dashboard don't need ADB keys.
    private val identity by lazy {
        KadbCert.configure(OkioFilePrivateKeyStore(context.noBackupFilesDir.resolve("host.pem").toOkioPath()))
    }

    fun focus(value: Boolean) {
        focused = value
    }

    fun stop() {
        val session = active ?: return
        session.stop()
        // Keep the output surface alive until MediaCodec releases it.
        if (!streaming) {
            active = null
            dismiss()
        }
    }

    private fun exitTarget(): Target? = targets.values.singleOrNull {
        shouldDisableWireless(disableOnExit,selected,it.key,it.usb,it.adb.connectionCheck())
    }

    suspend fun prepareExit(): ExitResult {
        if (exiting || controlling) return ExitResult.SKIPPED
        exiting = true
        PcAudioService.stop(context)
        return exitTarget()?.disableWirelessOnExit() ?: ExitResult.SKIPPED
    }

    fun destroy(finishing: Boolean) {
        focus(false)
        stop()
        val finalTarget = if (finishing && !exiting) exitTarget() else null
        val peers = targets.values.toList()
        val lastPlayback = playback
        targets.clear()
        scope.cancel()
        // A system window close may skip the Back handler. Give the input writer
        // time to restore the screen before shutting down that transport.
        CoroutineScope(Dispatchers.IO).launch {
            withTimeoutOrNull(1800) { lastPlayback?.join() }
            if (finalTarget != null) finalTarget.disableWirelessOnExit()
            peers.forEach { runCatching { it.adb.close() } }
        }
    }

    private fun close(target: Target) {
        // Do not block Activity teardown waiting for a device that left the network.
        CoroutineScope(Dispatchers.IO).launch { runCatching { target.adb.close() } }
    }

    private fun forget(target: Target) {
        targets.remove(target.address)
        if (selected == target.key) selected = null
        close(target)
    }

    private fun snapshot(): JSONObject {
        targets.values.filterNot { it.adb.connectionCheck() }.forEach(::forget)
        val devices = JSONArray()
        for (target in targets.values) devices.put(JSONObject()
            .put("serial", target.address).put("transport_id", target.id)
            .put("transport", if (target.usb) "Usb" else "Wireless")
            .put("status", "Online").put("model", target.model)
            .put("manufacturer", target.manufacturer).put("release", target.release).put("sdk", target.sdk))
        if (usb != null) {
            for (device in KadbUsb.devices(usb)) {
                val address = "USB-${device.deviceId}"
                if (address !in targets) devices.put(JSONObject()
                    .put("serial", address).put("transport_id", device.deviceId)
                    .put("transport", "Usb").put("status", "Unauthorized")
                    .put("model", runCatching { device.productName }.getOrNull() ?: "Android USB"))
            }
        }
        val remembered = history.read()
        return JSONObject().put("mode", "tracking")
            .put("tablet", context.resources.configuration.smallestScreenWidthDp >= 600)
            .put("disableOnExit", disableOnExit)
            .put("pcAudio", PcAudioService.phase)
            .put("appVersion", appVersion).put("remember", history.enabled)
            .put("lastDevice", remembered?.let {
                JSONObject().put("address",it.address).put("model",it.model)
                    .put("manufacturer",it.manufacturer).put("canVerify",it.tag.isNotEmpty())
            } ?: JSONObject.NULL)
            .put("version", "Kadb 2.1.5").put("devices", devices)
            .put("driver_issues", JSONArray()).put("selected", selected ?: JSONObject.NULL)
    }

    private fun start(args: JSONObject) {
        check(!connecting && active == null && focused)
        val key = args.getString("key")
        val target = targets.values.single { it.key == key && it.adb.connectionCheck() }
        val session = MirrorSession(StreamOptions(
            maxSize = args.getInt("maxSize"), fps = args.getInt("fps"),
            mbps = args.getInt("mbps"), screenOff = args.getBoolean("screenOff"),
            hostAudio = args.getBoolean("hostAudio"),
            lockAfterControl = args.optBoolean("lockAfterControl", true)
        ))
        selected = key
        active = session
        notice = null
        show(session, target.model, args.optBoolean("english")) { decoder ->
            if (active !== session || session.stopped || streaming) {
                decoder.close()
            } else {
                streaming = true
                playback = scope.launch {
                    try {
                        decoder.use {
                            target.control(session, decoder) { context.assets.open("scrcpy-server-v4.0") }
                        }
                    } catch (_: Exception) {
                        if (!session.stopped) session.fail()
                    } finally {
                        if (session.failed || !session.stopped) notice = "画面连接中断，请检查设备授权和网络后重试。"
                        if (session.lockUnconfirmed) notice = "未能确认锁屏请求，请检查被控端。"
                        session.stop()
                        streaming = false
                        active = null
                        dismiss()
                    }
                }
            }
        }
    }

    private suspend fun services(): JSONArray {
        val task = discovery?.takeIf { it.isActive } ?: scope.async { context.discover() }.also { discovery = it }
        return task.await()
    }

    private suspend fun connectOne(address: String, isUsb: Boolean, expected: LastDevice?) {
        identity
        targets[address]?.let { current ->
            if (current.checkOnline()) {
                if (expected != null && !expected.accepts(current)) throw DeviceMismatch()
                selected = current.key
                history.save(current)
                return
            }
            forget(current)
        }
        val adb = if (isUsb) {
            val device = KadbUsb.devices(usb).single { "USB-${it.deviceId}" == address }
            context.requestAccess(usb, device)
            KadbUsb.create(context, device)
        } else {
            val endpoint = Endpoint.parse(address)
            withContext(Dispatchers.IO) { endpoint.requireRemote() }
            Kadb.create(endpoint.host, endpoint.port, connectTimeout = 5000)
        }
        val target = Target.connect(address, nextId++, isUsb, adb, if (isUsb) "" else history.salt)
        if (expected != null && !expected.accepts(target)) {
            close(target)
            throw DeviceMismatch()
        }
        targets[address] = target
        selected = target.key
        history.save(target)
    }

    private suspend fun addTarget(address: String, isUsb: Boolean, saved: LastDevice? = null) {
        check(active == null && !connecting)
        connecting = true
        try {
            try {
                connectOne(address,isUsb,saved)
            } catch (error: Exception) {
                if (saved == null || error is DeviceMismatch || error is CancellationException) throw error
                // Only consider a single advertised connection port on the same host.
                val rows = services()
                val services = (0 until rows.length()).map {
                    val row = rows.getJSONArray(it)
                    row.getString(0) to row.getString(1)
                }
                val updated = saved.alternate(services) ?: throw error
                connectOne(updated,false,saved)
            }
        } finally {
            connecting = false
        }
    }

    private suspend fun refreshTargets() {
        check(!controlling && !connecting)
        connecting = true
        try {
            coroutineScope {
                targets.values.toList().map { target ->
                    async { if (target.checkOnline()) null else target }
                }.awaitAll().filterNotNull().forEach(::forget)
            }
        } finally {
            connecting = false
        }
    }

    suspend fun command(name: String, args: JSONObject): Any? {
        check(!exiting)
        return dispatch(name,args)
    }

    private suspend fun dispatch(name: String, args: JSONObject): Any? = when (name) {
        "runtime_status", "adb_refresh" -> {
            if (name == "adb_refresh") refreshTargets()
            val data = snapshot().put("busy", controlling || connecting)
            data.put("error", notice)
            notice = null
            data
        }
        "adb_select" -> {
            check(!controlling && !connecting)
            selected = targets.values.single { it.key == args.getString("key") }.key
            null
        }
        "usb_connect" -> addTarget(args.getString("address"), true)
        "wireless_services" -> services()
        "reconnect" -> {
            val last = checkNotNull(history.read())
            if (last.tag.isEmpty()) throw DeviceMismatch()
            addTarget(last.address, false, last)
        }
        "remember_device" -> {
            check(!controlling && !connecting)
            history.setRemember(args.getBoolean("enabled"))
        }
        "disable_wireless_on_exit" -> {
            check(!controlling && !connecting)
            preferences.edit().putBoolean("disableWirelessOnExit",args.getBoolean("enabled")).apply()
        }
        "forget_device" -> {
            check(!controlling && !connecting)
            history.clear()
        }
        "wireless_action" -> {
            check(!controlling && !connecting)
            val address = args.getString("address")
            when (args.getString("operation")) {
                "disconnect" -> targets[address]?.let(::forget)
                "connect" -> addTarget(address, false)
                "pair" -> {
                    identity
                    val endpoint = Endpoint.parse(address)
                    val code = args.getString("code")
                    require(code.matches(Regex("[0-9]{6}")))
                    check(pairing?.isActive != true)
                    val task = scope.async(Dispatchers.IO) {
                        endpoint.requireRemote()
                        Kadb.pair(endpoint.host, endpoint.port, code, "Kynk")
                    }
                    pairing = task
                    try { withTimeout(20000) { task.await() } }
                    finally {
                        task.cancel()
                        pairing = null
                    }
                }
                else -> error("Invalid operation")
            }
        }
        "pc_audio" -> {
            if (args.getBoolean("enabled")) {
                check(!controlling && focused)
                PcAudioService.start(context, args.optBoolean("english"))
            } else PcAudioService.stop(context)
        }
        "start_control" -> start(args)
        "stop_control" -> stop()
        else -> error("Unsupported command")
    }
}
