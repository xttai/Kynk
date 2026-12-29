package dev.rustinput.controller

import org.junit.Assert.*
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.net.URI

class UpdateReleaseTest {
    private val name = "Kynk-0.10.1-android.apk"
    private val hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    private val apk = ReleaseAsset(name,3,"sha256:$hash")
    private val sum = ReleaseAsset("$name.sha256",92,null)
    private val assets = listOf(apk,sum,ReleaseAsset("windows.exe",2345,null))
    private fun select(items: List<ReleaseAsset> = assets) =
        UpdateRelease.select("0.9.9","v0.10.1",false,false,items)!!

    @Test fun releaseRequiresStableNewerNumericVersion() {
        assertEquals("https://github.com/xttai/Kynk/releases/download/v0.10.1/$name",select().url)
        for (version in listOf("0.10.1","0.10.2","1.0.0")) {
            assertNull(UpdateRelease.select(version,"v0.10.1",false,false,emptyList()))
        }
        for (tag in listOf("0.10.1","v0.10.1-rc1","v01.10.1","v1.0","v-1.0.2","v1.0.2/../")) {
            assertThrows(IllegalArgumentException::class.java) {
                UpdateRelease.select("0.9.9",tag,false,false,assets)
            }
        }
        for (draft in listOf(true,false)) assertThrows(IllegalArgumentException::class.java) {
            UpdateRelease.select("0.9.9","v0.10.1",draft,!draft,assets)
        }
    }

    @Test fun rejectMissingDuplicateOversizedAndMismatchedAssets() {
        for (items in listOf(listOf(apk),listOf(sum),assets+apk,assets+sum,
            listOf(apk.copy(size=0),sum),listOf(apk.copy(size=67108865),sum),listOf(apk,sum.copy(size=513)))) {
            assertThrows(IllegalArgumentException::class.java) { select(items) }
        }
        assertEquals(hash,select().checksum("$hash  $name\r\n"))
        for (value in listOf("$hash  bad.apk","$hash  $name\nline","${hash.reversed()}  $name")) {
            assertThrows(IllegalArgumentException::class.java) { select().checksum(value) }
        }
    }

    @Test fun allowOnlyHttpsGitHubAssetRedirects() {
        val host = "release-assets.githubusercontent.com"
        assertTrue(UpdateRelease.assetRedirect(URI("https://$host/file?test")))
        for (url in listOf("http://$host/a","https://$host.evil.test","https://$host@evil.test/",
            "https://other@$host/a","https://$host:444/","file:///private","//$host/")) {
            assertFalse(UpdateRelease.assetRedirect(URI(url)))
        }
    }

    @Test fun requireNewerApkForThisAppAndExactlyTheInstalledSigners() {
        val release = select()
        val current = setOf("a","b")
        fun verify(name: String = "app", version: String? = release.version,
                   code: Long = 24, signatures: Set<String> = current) =
            release.verifyUpgrade("app",23,current,name,version,code,signatures)
        verify(signatures = setOf("b","a"))
        for (code in listOf(22L,23L)) assertThrows(IllegalArgumentException::class.java) { verify(code = code) }
        assertThrows(IllegalArgumentException::class.java) { verify(name = "other") }
        assertThrows(IllegalArgumentException::class.java) { verify(version = null) }
        assertThrows(IllegalArgumentException::class.java) { verify(version = "0.10.2") }
        for (set in listOf(emptySet(),setOf("a"),setOf("b","c"),current+"c")) {
            assertThrows(SignatureMismatch::class.java) { verify(signatures = set) }
        }
    }

    @Test fun verifyStreamBeforeInstallRejectTruncationCorruptionAndOverrun() {
        val output = ByteArrayOutputStream()
        copyVerified("abc".byteInputStream(),output,3,hash)
        assertEquals("abc",output.toString())
        for (text in listOf("ab","abd","abcd")) {
            assertThrows(IllegalArgumentException::class.java) {
                copyVerified(text.byteInputStream(),null,3,hash)
            }
        }
    }
}
