package dev.rustinput.controller

import java.io.InputStream
import java.io.OutputStream
import java.net.URI
import java.security.MessageDigest

internal data class ReleaseAsset(val name: String, val size: Long, val digest: String?)
internal class SignatureMismatch : Exception()

internal data class UpdateRelease(val version: String, val apk: ReleaseAsset) {
    val url get() = "https://github.com/xttai/Kynk/releases/download/v$version/${apk.name}"

    fun checksum(line: String): String {
        val hash = line.take(64).lowercase()
        require(hash.matches(Regex("[a-f0-9]{64}")))
        require(line.trimEnd().drop(64) == "  ${apk.name}")
        require(apk.digest == null || apk.digest.equals("sha256:$hash", ignoreCase = true))
        return hash
    }

    fun <T> verifyUpgrade(packageName: String, installedCode: Long, current: Set<T>,
                          archiveName: String, archiveVersion: String?, archiveCode: Long, signers: Set<T>) {
        require(archiveName == packageName && archiveVersion == version && archiveCode > installedCode)
        if (current.isEmpty() || current != signers) throw SignatureMismatch()
    }

    companion object {
        private fun parts(text: String): List<Int> {
            val numbers = text.split('.').map { it.toInt() }
            require(numbers.size == 3 && numbers.all { it >= 0 } && text == numbers.joinToString("."))
            return numbers
        }

        fun select(current: String, tag: String, draft: Boolean, prerelease: Boolean,
                   assets: List<ReleaseAsset>): UpdateRelease? {
            require(!draft && !prerelease && tag.startsWith("v"))
            val version = tag.drop(1)
            val old = parts(current)
            val next = parts(version)
            val i = next.indices.firstOrNull { next[it] != old[it] } ?: return null
            if (next[i] < old[i]) return null
            val name = "Kynk-$version-android.apk"
            val apk = requireNotNull(assets.singleOrNull { it.name == name })
            require(apk.size in 1..64L * 1024 * 1024)
            val sum = requireNotNull(assets.singleOrNull { it.name == "$name.sha256" })
            require(sum.size in 1..512L)
            return UpdateRelease(version, apk)
        }

        fun assetRedirect(uri: URI) = uri.scheme == "https" && uri.rawUserInfo == null &&
            uri.port == -1 && uri.fragment == null &&
            (uri.host == "release-assets.githubusercontent.com" || uri.host == "objects.githubusercontent.com")
    }
}

// The HTTP Content-Length is optional. Always bound actual bytes, including
// decoded chunked responses, and compute the digest while streaming to disk.
internal fun copyVerified(input: InputStream, output: OutputStream?, size: Long, hash: String,
                          checkActive: () -> Unit = {}) {
    val sha = MessageDigest.getInstance("SHA-256")
    val buffer = ByteArray(32 * 1024)
    var total = 0L
    while (true) {
        checkActive()
        val n = input.read(buffer)
        if (n < 0) break
        total += n
        require(total <= size)
        sha.update(buffer, 0, n)
        output?.write(buffer, 0, n)
    }
    require(total == size && sha.digest().joinToString("") { "%02x".format(it) } == hash)
}
