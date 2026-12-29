package dev.rustinput.controller

import android.annotation.SuppressLint
import android.app.*
import android.content.*
import android.os.Build
import android.os.IBinder
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.net.SocketTimeoutException

// A single playback session requested on either device. Never listen at boot.
class PcAudioService : Service() {
    companion object {
        private const val CHANNEL = "pc-playback"
        private const val REQUEST = "dev.rustinput.controller.PC_AUDIO"
        private const val START_FROM_PC = "dev.rustinput.controller.START_PC_AUDIO"
        private const val STOP = "dev.rustinput.controller.STOP_AUDIO"
        private const val ID = 40
        private val state = MutableStateFlow("off")
        val phases = state.asStateFlow()
        var phase: String
            get() = state.value
            private set(value) { state.value = value }
        val active get() = when (phase) {
            "starting", "connecting", "waiting", "playing" -> true
            else -> false
        }

        fun start(context: Context, english: Boolean) {
            if (active) return
            phase = "starting"
            try {
                context.startForegroundService(Intent(context, PcAudioService::class.java).putExtra("english", english))
            } catch (e: Exception) {
                phase = "error"
                throw e
            }
        }

        fun stop(context: Context) {
            phase = "off"
            context.stopService(Intent(context, PcAudioService::class.java))
        }
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var stream: PcStream? = null
    private var registered = false
    private var english = false
    private val request = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action != REQUEST || !isOrderedBroadcast || (phase != "waiting" && phase != "connecting")) return
            val ticket = stream?.ticket ?: return
            setResult(Activity.RESULT_OK, ticket, null)
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun notification(playing: Boolean): Notification {
        val manager = getSystemService(NotificationManager::class.java)
        val title = if (english) "PC audio" else "电脑声音"
        manager.createNotificationChannel(NotificationChannel(CHANNEL, title, NotificationManager.IMPORTANCE_LOW))
        val flags = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        val show = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP), flags)
        val stop = PendingIntent.getService(this, 0, Intent(this, PcAudioService::class.java).setAction(STOP), flags)
        val detail = if (playing) {
            if (english) "Playing PC audio" else "正在播放电脑声音"
        } else {
            if (english) "Waiting for the PC" else "等待电脑连接"
        }
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle("Kynk · $title").setContentText(detail)
            .setContentIntent(show).setOngoing(true).setOnlyAlertOnce(true)
            .addAction(Notification.Action.Builder(null, if (english) "Stop" else "停止", stop).build())
            .build()
    }

    @SuppressLint("UnspecifiedRegisterReceiverFlag")
    private fun advertise() {
        // Limit this exported, runtime-only receiver to privileged senders such as adb shell.
        val permission = "android.permission.DUMP"
        if (Build.VERSION.SDK_INT >= 33) {
            registerReceiver(request, IntentFilter(REQUEST), permission, null, RECEIVER_EXPORTED)
        } else {
            registerReceiver(request, IntentFilter(REQUEST), permission, null)
        }
        registered = true
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent == null || intent.action == STOP) {
            stop(this)
            return START_NOT_STICKY
        }
        if (stream != null) return START_NOT_STICKY
        val fromPc = intent.action == START_FROM_PC
        if (!fromPc && phase != "starting") {
            stopSelf(startId)
            return START_NOT_STICKY
        }
        english = intent.getBooleanExtra("english", resources.configuration.locales[0].language != "zh")
        try {
            startForeground(ID, notification(false))
            val channel = PcStream()
            stream = channel
            advertise()
            phase = if (fromPc) "connecting" else "waiting"
            scope.launch {
                val result = try {
                    withContext(Dispatchers.IO) {
                        channel.use {
                            it.receive({
                                scope.launch {
                                    if (phase == "waiting" || phase == "connecting") {
                                        phase = "playing"
                                        startForeground(ID, notification(true))
                                    }
                                }
                            }, fromPc, ::RemoteAudio)
                        }
                    }
                    "off"
                } catch (_: SocketTimeoutException) {
                    when (phase) {
                        "waiting" -> "expired"
                        "connecting" -> "off"
                        else -> "error"
                    }
                } catch (_: Exception) {
                    "error"
                }
                if (isActive && phase != "off") {
                    phase = result
                    stopSelf()
                }
            }
        } catch (_: Exception) {
            phase = "error"
            stopSelf()
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        scope.cancel()
        if (registered) unregisterReceiver(request)
        stream?.close()
        if (phase == "waiting" || phase == "connecting" || phase == "playing") phase = "off"
        stopForeground(STOP_FOREGROUND_REMOVE)
        super.onDestroy()
    }
}
