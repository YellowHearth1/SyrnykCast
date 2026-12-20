// The Android app (В-775). AGP 9 compiles Kotlin itself; AGP and the Compose compiler plugin come
// from the root build, so `core` and `app` share one Kotlin version.
plugins {
    id("com.android.application")
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "ua.syrnykcast.android"
    compileSdk = 37
    // The Build-Tools installed on the owner's computer, so Gradle downloads nothing into the SDK.
    buildToolsVersion = "37.0.0"

    defaultConfig {
        // The Tauri app is `ua.syrnykcast.app`. Until this app can do everything it does, both
        // install side by side, which the comparison of В-776 needs; the suffix goes away when
        // this app replaces the Tauri one.
        applicationId = "ua.syrnykcast.app"
        applicationIdSuffix = ".kotlin"
        minSdk = 24
        targetSdk = 37
        versionCode = 1
        versionName = "0.0.1"
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
        // VERSION_NAME for the User-Agent, so the version is written in one place.
        buildConfig = true
    }
}

dependencies {
    implementation(project(":core"))
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.material3)
    implementation(libs.compose.material.icons.core)
    implementation(libs.compose.ui)
    implementation(libs.compose.ui.tooling.preview)
    implementation(libs.activity.compose)
    implementation(libs.lifecycle.viewmodel.compose)
    implementation(libs.lifecycle.runtime.compose)
    implementation(libs.kotlinx.coroutines.android)
    debugImplementation(libs.compose.ui.tooling)
}
