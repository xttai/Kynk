plugins {
    id("com.android.application")
    kotlin("android")
}
android {
    namespace = "dev.rustinput.server"
    compileSdk = 34
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    defaultConfig { minSdk = 30; targetSdk = 34; versionCode = 10; versionName = "0.3.4" }
}
dependencies {
    implementation(project(":wire"))
    testImplementation("junit:junit:4.13.2")
}
