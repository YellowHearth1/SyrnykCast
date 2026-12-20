#!/usr/bin/env bash
# Android build of the SyrnykCast app (apps/syrnykcast-app).
#
#   scripts/android.sh          checks what is missing and prints the exact commands to install it
#   scripts/android.sh build    builds a test APK for phones (arm64), signed with the debug key
#   scripts/android.sh release  builds the release APK (unsigned until a release key is set up)
#
# Nothing is installed by this script: installing needs your sudo password and, for the Android
# SDK licences, your agreement. Paths follow the Arch and Artix packages: JDK 17 from the
# official repositories, the SDK parts and the NDK from the AUR (installed under /opt).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

JDK=/usr/lib/jvm/java-17-openjdk
SDK=${ANDROID_HOME:-/opt/android-sdk}
TARGETS=(aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android)

packages=()
commands=()
notes=()

has_dir_entries() { [[ -d "$1" ]] && [[ -n "$(ls -A "$1" 2>/dev/null)" ]]; }

ndk_home() {
  if [[ -n "${NDK_HOME:-}" && -d "$NDK_HOME" ]]; then printf '%s' "$NDK_HOME"; return; fi
  if [[ -d /opt/android-ndk ]]; then printf '%s' /opt/android-ndk; return; fi
  if has_dir_entries "$SDK/ndk"; then printf '%s/ndk/%s' "$SDK" "$(find "$SDK/ndk" -mindepth 1 -maxdepth 1 -printf '%f\n' | sort -V | tail -1)"; fi
}

check() {
  [[ -x "$JDK/bin/javac" ]] || packages+=(jdk17-openjdk)
  if ! command -v rustup >/dev/null; then
    packages+=(rustup)
    notes+=("Пакунок rustup замінить системний rust: на запитання про конфлікт відповідайте «y».")
    commands+=("rustup default stable")
    commands+=("rustup target add ${TARGETS[*]}")
  else
    local installed missing=()
    # Without a default toolchain rustup lists nothing; the targets then need one first.
    installed=$(rustup target list --installed 2>/dev/null) || commands+=("rustup default stable")
    for target in "${TARGETS[@]}"; do grep -qx "$target" <<<"$installed" || missing+=("$target"); done
    ((${#missing[@]} == 0)) || commands+=("rustup target add ${missing[*]}")
  fi
  [[ -x "$SDK/cmdline-tools/latest/bin/sdkmanager" ]] || packages+=(android-sdk-cmdline-tools-latest)
  has_dir_entries "$SDK/build-tools" || packages+=(android-sdk-build-tools)
  has_dir_entries "$SDK/platforms" || packages+=(android-platform)
  [[ -n "$(ndk_home)" ]] || packages+=(android-ndk)
  # Since Command-line Tools 23.0 `sdkmanager --licenses` silently does nothing (it hands over to
  # the new `android` program, which has no such command). Gradle asks for licences only when it
  # has to download a missing part of the SDK, and Tauri's template wants exactly what the AUR
  # packages install (platform 37, build tools 37), so their absence is not a blocker.
  if [[ ! -f "$HOME/.androidrc" ]] || ! grep -qx -- '--no-metrics' "$HOME/.androidrc"; then
    commands+=("echo --no-metrics >> ~/.androidrc")
    notes+=("Рядок --no-metrics у ~/.androidrc забороняє програмі Google android надсилати статистику використання.")
  fi
  cargo tauri --version >/dev/null 2>&1 || commands+=("cargo install tauri-cli --version '^2' --locked")
}

report() {
  if ((${#packages[@]} == 0 && ${#commands[@]} == 0)); then
    echo "Для Android усе встановлено. Зібрати APK: scripts/android.sh build"
    return 0
  fi
  echo "Для збирання Android бракує. Виконайте по черзі:"
  echo
  if ((${#packages[@]})); then echo "paru -S --needed ${packages[*]}"; fi
  for command in "${commands[@]}"; do echo "$command"; done
  for note in "${notes[@]}"; do printf '\n%s' "$note"; done
  echo
  return 1
}

# Android Gradle Plugin 9 asks for Build-Tools 36 by default, and Tauri's own Android libraries
# (the notification plugin, for one) for platform 36. Gradle would download them into the SDK, which
# needs accepted licences and a writable /opt/android-sdk. The AUR installs newer versions (37),
# which the plugin accepts, so every Android module of the project is told to use those, through
# `finalizeDsl`, the plugin's own hook for changing settings from outside a module.
OVERRIDE_MARK="// SyrnykCast: build every module with the platform and build tools that are installed."
use_installed_sdk() {
  local tools platform root=gen/android/build.gradle.kts
  tools=$(find "$SDK/build-tools" -mindepth 1 -maxdepth 1 -printf '%f\n' 2>/dev/null | sort -V | tail -1)
  platform=$(find "$SDK/platforms" -mindepth 1 -maxdepth 1 -printf '%f\n' 2>/dev/null | sed -n 's/^android-\([0-9]*\).*/\1/p' | sort -n | tail -1)
  [[ -n "$tools" && -n "$platform" && -f "$root" ]] || return 0
  # Written anew each time, so a newer installed version is picked up.
  sed -i "/^$(printf '%s' "$OVERRIDE_MARK" | sed 's/[]\/$*.^[]/\\&/g')$/,\$d" "$root"
  cat >>"$root" <<EOF
$OVERRIDE_MARK
subprojects {
    plugins.withId("com.android.application") {
        extensions.getByType(com.android.build.api.variant.ApplicationAndroidComponentsExtension::class.java).finalizeDsl { android ->
            android.compileSdk = $platform
            android.buildToolsVersion = "$tools"
        }
    }
    plugins.withId("com.android.library") {
        extensions.getByType(com.android.build.api.variant.LibraryAndroidComponentsExtension::class.java).finalizeDsl { android ->
            android.compileSdk = $platform
            android.buildToolsVersion = "$tools"
        }
    }
}
EOF
}

build() {
  export JAVA_HOME="$JDK" ANDROID_HOME="$SDK"
  NDK_HOME=$(ndk_home)
  export NDK_HOME
  cd apps/syrnykcast-app
  # The Android project is generated once from tauri.conf.json and kept out of git (see .gitignore).
  [[ -d gen/android ]] || cargo tauri android init
  use_installed_sdk
  # A debug build is signed with the local debug key, so a phone installs it for testing; a release
  # build is unsigned until a release key is set up (a decision for the publication).
  if [[ "${1:-debug}" == release ]]; then
    cargo tauri android build --apk --target aarch64
  else
    cargo tauri android build --apk --target aarch64 --debug
  fi
}

check
case "${1:-check}" in
  check) report ;;
  build) report >/dev/null || { report; exit 1; }; build debug ;;
  release) report >/dev/null || { report; exit 1; }; build release ;;
  *) echo "Невідома дія: $1. Можна: check, build, release." >&2; exit 2 ;;
esac
