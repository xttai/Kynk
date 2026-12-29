package dev.rustinput.controller

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.webkit.*
import android.widget.Toast
import kotlinx.coroutines.*
import org.json.JSONObject

class MainActivity : Activity() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private lateinit var web: WebView
    private lateinit var controller: Controller
    private lateinit var updates: AndroidUpdates
    private var resumed = false
    private var mirror: MirrorPane? = null
    private var previousBarBehavior = 0
    private var dark = false
    private var rendererGone = false
    private var exiting = false
    private var english = false
    private var audioEvents: Job? = null

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        controller = Controller(this, ::showMirror, ::dismissMirror)
        updates = AndroidUpdates(this) {
            resumed && hasWindowFocus() && !exiting && !controller.busy && !PcAudioService.active
        }
        scope.launch(Dispatchers.IO) { updates.cleanup() }
        web = WebView(this).apply {
            settings.apply {
                javaScriptEnabled = true
                domStorageEnabled = true
                allowFileAccess = false
                allowContentAccess = false
                mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            }
            importantForAutofill = android.view.View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
            webViewClient = LocalContent()
            addJavascriptInterface(Bridge(), "KynkAndroid")
        }
        setContentView(web)
        web.loadUrl("https://appassets.androidplatform.net/index.html")
    }

    // Restrict the bridge to packaged resources. No file/content access, frames, or remote navigation.
    private inner class LocalContent : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            rendererGone = true
            scope.cancel()
            controller.stop()
            finish()
            return true
        }
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse {
            val url = request.url
            val path = url.path.orEmpty()
            val mime = when (path.substringAfterLast('.')) {
                "js" -> "text/javascript"
                "css" -> "text/css"
                else -> "text/html"
            }
            if (url.scheme == "https" && url.authority == "appassets.androidplatform.net" &&
                (path == "/index.html" || path.matches(Regex("/assets/[a-zA-Z0-9_-]+[.](js|css)")))) {
                val stream = runCatching { assets.open("ui$path") }.getOrNull()
                if (stream != null) return WebResourceResponse(mime, "UTF-8", 200, "OK",
                    mapOf("Content-Security-Policy" to "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; frame-src 'none'; base-uri 'none'; form-action 'none'"), stream)
            }
            return WebResourceResponse("text/plain", "UTF-8", 404, "Not Found", emptyMap(), null)
        }
    }

    private inner class Bridge {
        @JavascriptInterface
        fun post(id: Int, name: String, json: String) {
            if (json.length > 4096) return
            scope.launch {
                var error: String? = null
                val args = runCatching { JSONObject(json) }.getOrNull() ?: return@launch
                val result = try {
                    when (name) {
                        "caption" -> styleBars(args.getBoolean("dark"))
                        "language" -> { english = args.getBoolean("english") }
                        "exit_app" -> exitApp()
                        "system_dark" -> isDark()
                        "open_app_settings" -> startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                            Uri.fromParts("package", packageName, null)))
                        "open_project" -> startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://github.com/xttai/Kynk")))
                        "open_releases" -> startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://github.com/xttai/Kynk/releases/latest")))
                        "check_update", "download_update", "install_update" -> updates.command(name)
                        else -> controller.command(name, args)
                    }
                } catch (e: Exception) {
                    error = when {
                        name == "open_app_settings" -> "请在系统「设置 → 应用 → Kynk」中打开电池设置，允许后台运行。"
                        e is DeviceMismatch -> "无法确认是上次的设备，请核对地址后手动连接。"
                        name == "reconnect" -> "重连失败。请检查无线调试首页的连接端口，通常无需重新配对。"
                        name == "usb_connect" -> "USB 连接失败，请检查 OTG、USB 调试和两端授权。"
                        args.optString("operation") == "pair" -> "配对失败，请检查配对端口和六位码。"
                        name == "wireless_action" -> "连接失败，请检查目标地址、连接端口和配对状态。"
                        else -> "操作失败，请刷新设备后重试。"
                    }
                    null
                }
                if (id > 0 && isActive) {
                    val reply = JSONObject().put("value", if (result is Unit) JSONObject.NULL else result ?: JSONObject.NULL)
                        .put("error", error)
                    web.evaluateJavascript("window.kynkReply($id,$reply)", null)
                }
            }
        }
    }

    @Suppress("DEPRECATION")
    private fun styleBars(dark: Boolean) {
        this.dark = dark
        val night = dark || mirror != null
        val bg = Color.parseColor(if (night) "#202020" else "#f3f3f3")
        val flags = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
            WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        window.statusBarColor = bg
        window.navigationBarColor = bg
        window.insetsController?.setSystemBarsAppearance(if (night) 0 else flags, flags)
        web.setBackgroundColor(bg)
    }

    private fun isDark() = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES

    override fun onConfigurationChanged(config: Configuration) {
        super.onConfigurationChanged(config)
        web.evaluateJavascript("window.dispatchEvent(new CustomEvent('kynk-dark',{detail:${isDark()}}))", null)
    }

    private fun showMirror(session: MirrorSession, name: String, english: Boolean, ready: (VideoOutput) -> Unit) {
        val pane = MirrorPane(this, session, name, english, ready, controller::stop)
        mirror = pane
        web.visibility = View.INVISIBLE
        web.onPause()
        styleBars(dark)
        setMirrorFullscreen(true)
        addContentView(pane, ViewGroup.LayoutParams(-1, -1))
    }

    @Suppress("DEPRECATION")
    private fun setMirrorFullscreen(active: Boolean) {
        window.setDecorFitsSystemWindows(!active)
        window.insetsController?.apply {
            if (active) {
                previousBarBehavior = systemBarsBehavior
                systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                hide(WindowInsets.Type.systemBars())
            } else {
                systemBarsBehavior = previousBarBehavior
                show(WindowInsets.Type.systemBars())
            }
        }
    }

    private fun dismissMirror() {
        val pane = mirror
        mirror = null
        if (pane != null) (pane.parent as? ViewGroup)?.removeView(pane)
        if (!rendererGone && !isDestroyed) {
            setMirrorFullscreen(false)
            web.visibility = View.VISIBLE
            if (resumed) web.onResume()
            styleBars(dark)
            web.evaluateJavascript("window.dispatchEvent(new Event('kynk-status'))", null)
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (!hasFocus) mirror?.cancelTouches()
        controller.focus(hasFocus && resumed)
    }

    override fun onResume() {
        super.onResume()
        resumed = true
        if (!rendererGone && mirror == null) web.onResume()
        audioEvents = scope.launch {
            PcAudioService.phases.collect {
                if (mirror == null && !rendererGone) {
                    web.evaluateJavascript("window.dispatchEvent(new Event('kynk-status'))", null)
                }
            }
        }
        controller.focus(hasWindowFocus())
    }

    override fun onPause() {
        resumed = false
        audioEvents?.cancel()
        audioEvents = null
        mirror?.cancelTouches()
        controller.focus(false)
        if (!rendererGone) web.onPause()
        super.onPause()
    }

    override fun onStop() {
        // A visible freeform or split-screen window can be paused and unfocused.
        // Hiding the Activity ends mirroring. PC audio has its own foreground service.
        controller.stop()
        super.onStop()
    }

    private fun exitApp() {
        if (exiting || isFinishing || controller.controlling || !resumed || !hasWindowFocus()) return
        exiting = true
        scope.launch {
            if (controller.prepareExit() == ExitResult.UNCONFIRMED && isActive) {
                Toast.makeText(applicationContext,
                    if (english) "Check the remote device. Wireless debugging status could not be confirmed."
                    else "未能确认无线调试已关闭，请在被控端检查。", Toast.LENGTH_LONG).show()
            }
            if (isActive) finish()
        }
    }

    @Deprecated("Android back")
    override fun onBackPressed() {
        when {
            controller.controlling -> controller.stop()
            else -> web.evaluateJavascript("window.kynkBack?.()") {
                if (it != "true") exitApp()
            }
        }
    }

    override fun onDestroy() {
        controller.destroy(isFinishing && !isChangingConfigurations && !rendererGone)
        rendererGone = true
        scope.cancel()
        web.removeJavascriptInterface("KynkAndroid")
        web.destroy()
        super.onDestroy()
    }
}
