plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "ua.syrnykcast.unifiedpush"
    compileSdk = 36

    defaultConfig {
        minSdk = 24
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.9.0")
    // UnifiedPush connector (Apache-2.0), https://codeberg.org/UnifiedPush/android-connector
    implementation("org.unifiedpush.android:connector:3.3.6")
    implementation(project(":tauri-android"))
}
