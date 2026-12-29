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
    defaultConfig { minSdk = 30; targetSdk = 34; versionCode = 16; versionName = "0.4.1" }
    buildTypes {
        release {
            isMinifyEnabled = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }
}
dependencies {
    implementation(project(":wire"))
    testImplementation("junit:junit:4.13.2")
}
