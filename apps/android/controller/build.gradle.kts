// Keep the controller's ADB dependencies and Kotlin toolchain out of the Windows server APK.
plugins {
    id("com.android.application") version "9.2.1"
    kotlin("android") version "2.4.20" apply false
}

android {
    namespace = "dev.rustinput.controller"
    compileSdk = 37
    defaultConfig {
        minSdk = 30
        targetSdk = 34
        // Keep upgrades from the previous desktop-numbered debug build installable.
        versionCode = 24
        versionName = "0.4.1"
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    sourceSets["main"].assets.directories.add("build/generated/controller")
    // Keep one universal APK. Compress the bytecode and all ABI slices, so
    // only the device's own Conscrypt library needs to be extracted at install.
    packaging.dex.useLegacyPackaging = true
    packaging.jniLibs.useLegacyPackaging = true
    packaging.resources.excludes += setOf("META-INF/versions/*/OSGI-INF/MANIFEST.MF", "META-INF/*.SF")
    packaging.resources.merges += setOf("META-INF/LICENSE.md", "META-INF/NOTICE.md")
}
val ui = file("build/ui")
val server = file("build/dependencies/scrcpy-server-v4.0")
val license = file("build/dependencies/LICENSE")
val bundleController by tasks.registering(Sync::class) {
    from(ui) { into("ui") }
    from(server)
    from(license) { rename { "scrcpy-LICENSE.txt" } }
    into(layout.buildDirectory.dir("generated/controller"))
    doFirst {
        check(server.isFile && license.isFile && ui.resolve("index.html").isFile) {
            "Build the Android UI and fetch scrcpy first. See scripts/build-controller.ps1."
        }
    }
}

tasks.named("preBuild") { dependsOn(bundleController) }

// Kadb's AAR contains Java 25 bytecode. D8 converts it for Android, while host tests
// run that bytecode directly. Leave the server and the Gradle daemon on JDK 17.
tasks.withType<Test>().configureEach {
    javaLauncher.set(javaToolchains.launcherFor { languageVersion.set(JavaLanguageVersion.of(25)) })
}

dependencies {
    // FileProvider uses the same Core already packaged with Kadb.
    implementation("androidx.core:core:1.7.0") { isTransitive = false }
    implementation("com.flyfishxu:kadb:2.1.5") {
        exclude(group = "org.lsposed.hiddenapibypass")
    }
    implementation("org.conscrypt:conscrypt-android:2.10.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")
    testImplementation("junit:junit:4.13.2")
}
