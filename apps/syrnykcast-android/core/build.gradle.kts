// The client's rules in plain Kotlin: no Android, no network library, tested on the JVM.
plugins {
    alias(libs.plugins.kotlin.jvm)
    alias(libs.plugins.kotlin.serialization)
}

// Java 17 bytecode, which Android 7 and newer run after desugaring.
java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

kotlin {
    explicitApi()
    compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) }
}

// One list of blocked sites for the server, the Tauri app and this app (В-736).
sourceSets {
    main {
        resources.srcDir(rootProject.file("../../crates/syrnyk-core/data"))
        resources.include("blocked-sites.toml")
    }
}

dependencies {
    implementation(libs.kotlinx.serialization.json)
    testImplementation(libs.junit)
    testImplementation(kotlin("test-junit"))
}
