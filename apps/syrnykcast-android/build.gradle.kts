// The Kotlin plugins and AGP load once here, in one class loader, so `core` and `app` share one
// Kotlin version. AGP is left out with `-Psyrnyk.coreOnly=true`, for machines without Google's
// Maven or the Android SDK.
buildscript {
    repositories {
        google {
            // Only Android's own groups come from Google's Maven; everything else from Maven Central.
            content {
                includeGroupByRegex("""com\.android(\..*)?""")
                includeGroupByRegex("""com\.google\.android(\..*)?""")
                includeGroupByRegex("""androidx(\..*)?""")
            }
        }
        mavenCentral()
    }
    if (providers.gradleProperty("syrnyk.coreOnly").orNull != "true") {
        dependencies { classpath(libs.android.gradle.plugin) }
    }
}

plugins {
    alias(libs.plugins.kotlin.jvm) apply false
    alias(libs.plugins.kotlin.serialization) apply false
    alias(libs.plugins.kotlin.compose) apply false
}
