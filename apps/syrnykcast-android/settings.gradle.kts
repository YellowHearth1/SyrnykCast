// SyrnykCast for Android: Kotlin, Jetpack Compose and Material 3 (В-775…В-779).
//
// `core` is plain Kotlin for the JVM: the rules of the client, tested without Android.
// `app` is the Android app. `-Psyrnyk.coreOnly=true` leaves it out, for machines without the
// Android SDK (the agent's sandbox, CI jobs that only test `core`).

pluginManagement {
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
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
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
}

rootProject.name = "syrnykcast-android"

include(":core")
if (providers.gradleProperty("syrnyk.coreOnly").orNull != "true") {
    include(":app")
}
