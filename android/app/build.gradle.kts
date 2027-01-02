import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// The engine. Security fixes of Firefox reach Aero only through this line: docs/notes/android.md
val gecko = "162.0.20261218144139"
val release = "0.1.0"

// Outside the repository. Without it a release build is not signed.
val key = Properties().apply {
    val file = rootProject.file("keystore.properties")
    if (file.exists()) file.inputStream().use { load(it) }
}

android {
    namespace = "aero"
    compileSdk { version = release(37) { minorApiLevel = 2 } }

    defaultConfig {
        applicationId = "io.github.mehmet_esat.aero"
        minSdk = 29
        targetSdk = 36
        versionName = release
        val (major, minor, patch) = release.split('.').map(String::toInt)
        versionCode = major * 10000 + minor * 100 + patch
    }

    splits.abi {
        isEnable = true
        reset()
        include("arm64-v8a", "armeabi-v7a", "x86_64")
        isUniversalApk = false
    }

    signingConfigs {
        if (!key.isEmpty) create("release") {
            storeFile = file(key.getProperty("file"))
            storePassword = key.getProperty("password")
            keyAlias = "aero"
            keyPassword = key.getProperty("password")
        }
    }

    buildTypes {
        debug { applicationIdSuffix = ".dev" }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release")
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    testOptions.unitTests.isReturnDefaultValues = true

    // Compressed in the APK: a third of the download.
    packaging.jniLibs.useLegacyPackaging = true

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation("org.mozilla.geckoview:geckoview:$gecko")
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.core:core-ktx:1.20.0")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20250517")
}
