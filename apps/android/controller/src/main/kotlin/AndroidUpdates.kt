package dev.rustinput.controller

import android.app.Activity
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import androidx.core.content.FileProvider
import kotlinx.coroutines.*
import kotlinx.coroutines.sync.Mutex
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.net.URI
import javax.net.ssl.HttpsURLConnection

private const val LATEST = "https://api.github.com/repos/xttai/Kynk/releases/latest"

private fun <T> fetch(address: String, read: (InputStream) -> T): T {
    var uri = URI(address)
    repeat(4) {
        val connection = uri.toURL().openConnection() as HttpsURLConnection
        try {
            connection.instanceFollowRedirects = false
            connection.connectTimeout = 10000
            connection.readTimeout = 15000
            connection.useCaches = false
            connection.setRequestProperty("User-Agent", "Kynk-Android")
            when (connection.responseCode) {
                200 -> return connection.inputStream.use(read)
                301, 302, 303, 307, 308 -> {
                    require(address != LATEST)
                    uri = URI(requireNotNull(connection.getHeaderField("Location")))
                    require(UpdateRelease.assetRedirect(uri))
                }
                else -> throw IOException("GitHub request failed")
            }
        } finally {
            connection.disconnect()
        }
    }
    throw IOException("Too many redirects")
}

private fun fetchText(url: String, limit: Int) = fetch(url) { stream ->
    val bytes = ByteArrayOutputStream()
    val buffer = ByteArray(minOf(limit, 8192))
    while (true) {
        val n = stream.read(buffer)
        if (n < 0) break
        require(bytes.size() + n <= limit)
        bytes.write(buffer, 0, n)
    }
    bytes.toString("UTF-8")
}

private fun latest(current: String): UpdateRelease? {
    val json = JSONObject(fetchText(LATEST, 512 * 1024))
    val items = json.getJSONArray("assets")
    val assets = List(items.length()) { i ->
        val item = items.getJSONObject(i)
        ReleaseAsset(item.getString("name"), item.getLong("size"),
            if (item.isNull("digest")) null else item.getString("digest"))
    }
    return UpdateRelease.select(current, json.getString("tag_name"), json.getBoolean("draft"),
        json.getBoolean("prerelease"), assets)
}

// Only native code selects a release, URL, checksum, file and installer URI.
// This class lives with the Activity. Never prompt on a background completion.
internal class AndroidUpdates(private val activity: Activity, private val idle: () -> Boolean) {
    private companion object {
        val operation = Mutex()
    }
    private val directory = activity.cacheDir.resolve("updates")
    private var candidate: UpdateRelease? = null
    private var hash: String? = null
    private val pm = activity.packageManager
    private val installed by lazy {
        pm.getPackageInfo(activity.packageName, PackageManager.GET_SIGNING_CERTIFICATES)
    }

    // Remove artifacts from a successful install on first launch of the new version.
    fun cleanup() {
        if (!operation.tryLock()) return
        try {
            directory.listFiles()?.forEach {
                if (it.name.startsWith("download-") || it.name == "Kynk-${installed.versionName}-android.apk" ||
                    System.currentTimeMillis() - it.lastModified() > 24 * 60 * 60 * 1000L) it.delete()
            }
        } finally { operation.unlock() }
    }

    private fun verify(file: File, release: UpdateRelease) {
        val apk = requireNotNull(pm.getPackageArchiveInfo(file.path, PackageManager.GET_SIGNING_CERTIFICATES))
        release.verifyUpgrade(activity.packageName, installed.longVersionCode,
            requireNotNull(installed.signingInfo).apkContentsSigners.toSet(),
            apk.packageName, apk.versionName, apk.longVersionCode,
            requireNotNull(apk.signingInfo).apkContentsSigners.toSet())
    }

    private suspend fun download(release: UpdateRelease): String = withContext(Dispatchers.IO) {
        val expected = release.checksum(fetchText(release.url + ".sha256", 512))
        ensureActive()
        directory.mkdirs()
        val temp = File.createTempFile("download-", ".apk", directory)
        try {
            fetch(release.url) { input ->
                temp.outputStream().use { output ->
                    copyVerified(input, output, release.apk.size, expected) { ensureActive() }
                }
            }
            verify(temp, release)
            ensureActive()
            if (!temp.renameTo(directory.resolve(release.apk.name))) throw IOException("Cache unavailable")
            expected
        } finally {
            temp.delete()
        }
    }

    private suspend fun install(release: UpdateRelease, expected: String): String {
        val file = directory.resolve(release.apk.name)
        withContext(Dispatchers.IO) {
            require(file.isFile)
            file.inputStream().use { copyVerified(it, null, release.apk.size, expected) }
            verify(file, release)
        }
        if (!idle()) return "busy"
        if (!pm.canRequestPackageInstalls()) {
            activity.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                Uri.fromParts("package", activity.packageName, null)))
            return "permission"
        }
        val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.updates", file)
        activity.startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
        return "installer"
    }

    suspend fun command(name: String): JSONObject {
        fun result(state: String) = JSONObject().put("state", state)
            .put("version", candidate?.version).put("size", candidate?.apk?.size)
        if (!operation.tryLock()) return result("busy")
        try {
            if (name == "check_update") {
                candidate = null
                hash = null
                candidate = withTimeout(30000) {
                    withContext(Dispatchers.IO) { latest(requireNotNull(installed.versionName)) }
                }
                return result(when {
                    candidate == null -> "current"
                    activity.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0 -> "debug"
                    else -> "available"
                })
            }
            val release = requireNotNull(candidate)
            if (activity.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0) return result("debug")
            if (!idle()) return result("busy")
            if (name == "download_update") {
                hash = withTimeout(150000) { download(release) }
                return result("ready")
            }
            require(name == "install_update")
            return result(install(release, requireNotNull(hash)))
        } catch (_: SignatureMismatch) {
            return result("signature")
        } catch (_: TimeoutCancellationException) {
            return result("network")
        } catch (e: CancellationException) {
            throw e
        } catch (_: IllegalArgumentException) {
            return result("invalid")
        } catch (_: Exception) {
            return result(if (name == "install_update") "failed" else "network")
        } finally {
            operation.unlock()
        }
    }
}
