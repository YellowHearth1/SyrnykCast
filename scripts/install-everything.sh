#!/usr/bin/env bash
# Installs what the owner's computer still needs for SyrnykCast (В-336, В-337):
#   1. RustTheater in OBS through OBS-Legacy, instead of RewardsTheater;
#   2. the Android tools (rustup, SDK parts, NDK, licences, Tauri CLI) and the app's APK.
#
#   scripts/install-everything.sh            everything
#   scripts/install-everything.sh obs        only RustTheater in OBS
#   scripts/install-everything.sh android    only Android
#   scripts/install-everything.sh --dry-run  show what would run, change nothing
#
# Run it as yourself, not as root: it asks for the sudo password when a step needs it. Every step
# is written to logs/install-<time>.log, and logs/install-<time>-report.txt sums up what worked,
# what failed and the last lines of each failure, so whoever helps can read it.
# Nothing is sent anywhere; the logs stay in this folder (and out of git).
set -uo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 1
ROOT=$PWD

STAMP=$(date +%Y%m%d-%H%M%S)
LOG_DIR="$ROOT/logs"
LOG="$LOG_DIR/install-$STAMP.log"
REPORT="$LOG_DIR/install-$STAMP-report.txt"
JDK=/usr/lib/jvm/java-17-openjdk
SDK=/opt/android-sdk
TARGETS=(aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android)
OBS_SETTINGS="$HOME/.config/obs-legacy/settings.env"
PLUGINS_LOCAL="$HOME/.config/obs-legacy/plugins.local"
# A failed step keeps this many of its last lines in the report.
TAIL_LINES=80

DRY_RUN=0
WHAT=all
for argument in "$@"; do
  case "$argument" in
    --dry-run) DRY_RUN=1 ;;
    obs | android | all) WHAT=$argument ;;
    *) echo "Невідомий параметр: $argument. Можна: obs, android, --dry-run." >&2; exit 2 ;;
  esac
done

results=()

say() { printf '\n\033[1m== %s\033[0m\n' "$1"; }

# Runs one step under `script`, so prompts of sudo, paru and sdkmanager work as usual while
# everything they print also lands in the log. Records the result for the report.
step() {
  local name=$1
  shift
  local command
  command=$(printf '%q ' "$@")
  say "$name"
  printf '\n=== STEP: %s ===\n$ %s\n' "$name" "$command" >>"$LOG"
  if ((DRY_RUN)); then
    echo "(пробний запуск) $command"
    results+=("$name|пробно|0|0")
    return 0
  fi
  local started=$SECONDS code=0
  SHELL=/bin/bash script -q -e -a -c "$command" "$LOG" || code=$?
  local status=OK
  ((code == 0)) || status=ПОМИЛКА
  results+=("$name|$status|$code|$((SECONDS - started))")
  return "$code"
}

skip() {
  say "$1"
  echo "Пропущено: $2"
  printf '\n=== STEP: %s ===\nпропущено: %s\n' "$1" "$2" >>"$LOG"
  results+=("$1|пропущено|-|0")
}

# --- What is already there -------------------------------------------------------------------

has_dir_entries() { [[ -d "$1" ]] && [[ -n "$(ls -A "$1" 2>/dev/null)" ]]; }
ndk_home() {
  if [[ -d /opt/android-ndk ]]; then echo /opt/android-ndk; return; fi
  if has_dir_entries "$SDK/ndk"; then echo "$SDK/ndk/$(find "$SDK/ndk" -mindepth 1 -maxdepth 1 -printf '%f\n' | sort -V | tail -1)"; fi
}

missing_packages() {
  local missing=()
  [[ -x "$JDK/bin/javac" ]] || missing+=(jdk17-openjdk)
  command -v rustup >/dev/null || missing+=(rustup)
  [[ -x "$SDK/cmdline-tools/latest/bin/sdkmanager" ]] || missing+=(android-sdk-cmdline-tools-latest)
  has_dir_entries "$SDK/build-tools" || missing+=(android-sdk-build-tools)
  has_dir_entries "$SDK/platforms" || missing+=(android-platform)
  [[ -n "$(ndk_home)" ]] || missing+=(android-ndk)
  echo "${missing[*]}"
}

missing_targets() {
  local installed missing=()
  installed=$(rustup target list --installed 2>/dev/null) || installed=""
  for target in "${TARGETS[@]}"; do grep -qx "$target" <<<"$installed" || missing+=("$target"); done
  echo "${missing[*]}"
}

# Facts for the report: enough to understand a failure without asking the owner anything.
facts() {
  echo "Час: $(date '+%Y-%m-%d %H:%M:%S %Z')"
  echo "Система: $(. /etc/os-release 2>/dev/null && echo "$PRETTY_NAME"), ядро $(uname -r), ядер $(nproc), пам'яті $(LC_ALL=C free -h | awk '/^Mem/{print $2}')"
  echo "Вільне місце: / $(df -h / | awk 'NR==2{print $4}'), домівка $(df -h "$HOME" | awk 'NR==2{print $4}')"
  echo "Мова: LANG=${LANG:-}"
  echo "Пакунки:"
  pacman -Q rust rustup jdk17-openjdk android-sdk android-sdk-cmdline-tools-latest android-sdk-build-tools android-platform android-ndk \
    obs-studio-legacy-580xx rewards-theater-obs-legacy-580xx rusttheater-obs-legacy-580xx 2>&1 | sed 's/^/  /'
  echo "Java за замовчуванням: $(java -version 2>&1 | head -1); JDK 17: $([[ -x $JDK/bin/javac ]] && echo є || echo немає)"
  echo "Rust: $(rustc --version 2>&1); $(cargo --version 2>&1)"
  if command -v rustup >/dev/null; then
    echo "rustup: $(rustup show active-toolchain 2>&1 | head -1); цілі Android, яких бракує: $(missing_targets)"
  else
    echo "rustup: не встановлено"
  fi
  echo "Android SDK: $(find "$SDK" -mindepth 1 -maxdepth 1 -printf '%f ' 2>&1); NDK: $(ndk_home); власник SDK: $(stat -c '%U' "$SDK" 2>&1); статистика android вимкнена: $(grep -qsx -- '--no-metrics' "$HOME/.androidrc" && echo так || echo ні)"
  echo "Tauri CLI: $(cargo tauri --version 2>&1 | head -1)"
  echo "OBS-Legacy: $(obs-legacy --version 2>&1 | head -1)"
  echo "Плагіни OBS-Legacy: $(grep '^OBS_PLUGINS=' "$OBS_SETTINGS" 2>/dev/null)"
  echo "Свій плагін RustTheater у plugins.local: $(grep -c '^rusttheater|' "$PLUGINS_LOCAL" 2>/dev/null)"
  echo "RustTheater: $(git -C "$HOME/RustTheater" log -1 --format='%h %s' 2>&1)"
  echo "SyrnykCast: $(git -C "$ROOT" log -1 --format='%h %s' 2>&1)"
}

# --- RustTheater in OBS ----------------------------------------------------------------------

obs_part() {
  local script_path
  script_path=$(obs-legacy --script-path 2>/dev/null) || script_path=""
  if [[ -z "$script_path" || ! -f "$script_path" ]]; then
    skip "RustTheater в OBS" "немає OBS-Legacy (obs-legacy --script-path нічого не дав)."
    return
  fi
  if ! grep -q '^rusttheater|' "$PLUGINS_LOCAL" 2>/dev/null; then
    say "Рядок RustTheater у списку своїх плагінів"
    if ((!DRY_RUN)); then
      mkdir -p "$(dirname "$PLUGINS_LOCAL")"
      grep -v '^#' "$HOME/RustTheater/packaging/obs-legacy.plugins.local" | sed "s#/home/you/RustTheater#$HOME/RustTheater#" >>"$PLUGINS_LOCAL"
    fi
  fi
  # Both plugins together would play every Twitch reward twice: RustTheater takes RewardsTheater's place.
  local current wanted
  current=$(grep '^OBS_PLUGINS=' "$OBS_SETTINGS" 2>/dev/null | cut -d= -f2-)
  wanted=$(tr ',' '\n' <<<"$current" | grep -v -x -e 'rewards-theater' -e 'rusttheater' -e '' | paste -sd, -)
  wanted=${wanted:+$wanted,}rusttheater
  say "Плагіни OBS: RustTheater замість RewardsTheater"
  echo "Було:  ${current:-за замовчуванням}"
  echo "Стане: $wanted"
  printf '\n=== STEP: плагіни OBS ===\nбуло: %s\nстане: %s\n' "$current" "$wanted" >>"$LOG"
  if ((!DRY_RUN)); then
    cp -p "$OBS_SETTINGS" "$OBS_SETTINGS.before-rusttheater-$STAMP"
    if grep -q '^OBS_PLUGINS=' "$OBS_SETTINGS"; then
      sed -i "s|^OBS_PLUGINS=.*|OBS_PLUGINS=$wanted|" "$OBS_SETTINGS"
    else
      echo "OBS_PLUGINS=$wanted" >>"$OBS_SETTINGS"
    fi
  fi
  echo "Зараз OBS-Legacy збере OBS і плагіни під цей комп'ютер (зазвичай 15–25 хвилин) і попросить пароль sudo, щоб поставити пакунки."
  if step "Збирання OBS з RustTheater" bash "$script_path" install; then
    if ((DRY_RUN)) || pacman -Q rusttheater-obs-legacy-580xx >/dev/null 2>&1; then
      echo "RustTheater встановлено. Відкрийте OBS: панель RustTheater у меню «Доки»."
    else
      results+=("Перевірка пакунка RustTheater|ПОМИЛКА|1|0")
      echo "OBS-Legacy завершився, але пакунка rusttheater-obs-legacy-580xx немає."
    fi
  fi
}

# --- Android ---------------------------------------------------------------------------------

android_part() {
  local missing
  missing=$(missing_packages)
  if [[ -z "$missing" ]]; then
    skip "Пакунки для Android" "усе вже встановлено."
  else
    echo
    echo "Зараз paru поставить: $missing."
    echo "Якщо спитає про конфлікт rustup і rust — відповідайте «y»: rustup замінить rust."
    # shellcheck disable=SC2086 # The list is split into package names on purpose.
    if ! step "Пакунки для Android" paru -S --needed $missing; then
      if [[ -z "$(ndk_home)" ]]; then
        # The chaotic-aur mirror once served a cut NDK file (280 of 663 MiB); a fresh download
        # usually helps, and building from the AUR avoids the mirror altogether.
        echo "NDK не встановився. Прибираю пошкоджений файл із кешу pacman і пробую ще раз."
        step "Прибрати пошкоджений NDK з кешу" sudo find /var/cache/pacman/pkg -maxdepth 1 -name 'android-ndk-*.pkg.tar.zst*' -delete
        read -ra still_missing <<<"$(missing_packages)"
        if ! step "Пакунки для Android, друга спроба" paru -S --needed "${still_missing[@]}"; then
          echo "Знову не вдалося. Збираю NDK з AUR, без дзеркала chaotic-aur (завантажить NDK з сайту Google)."
          step "NDK з AUR" paru -S --needed aur/android-ndk
          missing=$(missing_packages)
          # shellcheck disable=SC2086
          [[ -z "$missing" ]] || step "Решта пакунків для Android" paru -S --needed $missing
        fi
      fi
    fi
  fi
  if ! command -v rustup >/dev/null; then
    skip "Rust для Android" "rustup не встановився, тож цілі Android і Tauri CLI поставити не можна."
    return
  fi
  if ! rustup show active-toolchain >/dev/null 2>&1; then
    step "rustup: стабільний Rust" rustup default stable || return
  fi
  local targets
  targets=$(missing_targets)
  if [[ -n "$targets" ]]; then
    # shellcheck disable=SC2086
    step "Цілі Rust для Android" rustup target add $targets || return
  else
    skip "Цілі Rust для Android" "усі вже є."
  fi
  # Google's new `android` program sends usage statistics unless told not to; `sdkmanager --licenses`
  # no longer does anything since Command-line Tools 23.0 (see scripts/android.sh).
  if ! grep -qsx -- '--no-metrics' "$HOME/.androidrc"; then
    say "Без статистики для Google"
    ((DRY_RUN)) || echo '--no-metrics' >>"$HOME/.androidrc"
    echo "Записано --no-metrics у ~/.androidrc: програма android не надсилатиме статистику використання."
  fi
  if ! cargo tauri --version >/dev/null 2>&1; then
    echo "Ставлю Tauri CLI: компіляція займе 5–10 хвилин."
    step "Tauri CLI" cargo install tauri-cli --version '^2' --locked || return
  fi
  if step "Збирання APK" "$ROOT/scripts/android.sh" build; then
    local apk
    apk=$(find "$ROOT/apps/syrnykcast-app/gen/android" -name '*.apk' -newer "$STARTED" 2>/dev/null | head -1)
    echo "APK: ${apk:-не знайдено}"
    printf 'APK: %s\n' "${apk:-не знайдено}" >>"$LOG"
  fi
}

# --- Run -------------------------------------------------------------------------------------

if ((EUID == 0)); then
  echo "Запустіть без sudo, від свого користувача: скрипт сам попросить пароль, коли треба." >&2
  exit 1
fi
mkdir -p "$LOG_DIR"
: >"$LOG"
# Files newer than this one were made by this run (the APK).
STARTED="$LOG_DIR/.started-$STAMP"
touch "$STARTED"
trap 'rm -f "$STARTED"' EXIT
echo "Журнал: $LOG"
command -v paru >/dev/null || echo "Увага: немає paru. Для Android він потрібен."
# Android packages come from chaotic-aur; the AUR itself is needed only to build the NDK when the
# mirror's copy is broken, so a silent AUR is a warning, not a stop.
curl -s -o /dev/null --max-time 15 'https://aur.archlinux.org/rpc/v5/info?arg[]=paru' \
  || echo "Увага: AUR зараз не відповідає. Якщо NDK доведеться збирати з AUR, цей крок може не вдатися — тоді запустіть скрипт пізніше."

case "$WHAT" in
  obs) obs_part ;;
  android) android_part ;;
  all) obs_part; android_part ;;
esac

{
  echo "Звіт scripts/install-everything.sh ($WHAT$( ((DRY_RUN)) && echo ', пробний запуск'))"
  echo "Повний журнал: $LOG"
  echo
  echo "Кроки:"
  for row in "${results[@]}"; do
    IFS='|' read -r name status code seconds <<<"$row"
    printf '  %-45s %-10s код %-4s %s с\n' "$name" "$status" "$code" "$seconds"
  done
  echo
  echo "Стан системи після роботи:"
  facts | sed 's/^/  /'
  for row in "${results[@]}"; do
    IFS='|' read -r name status _ _ <<<"$row"
    [[ $status == ПОМИЛКА ]] || continue
    echo
    echo "--- Останні рядки кроку «$name» ---"
    # The step's part of the log, without colour codes and carriage returns.
    awk -v marker="=== STEP: $name ===" 'index($0, marker) {keep = 1; out = ""; next} /^=== STEP: / && keep {keep = 0} keep {out = out $0 "\n"} END {printf "%s", out}' "$LOG" \
      | sed -e 's/\x1b\[[0-9;?]*[A-Za-z]//g' -e 's/\r$//' -e 's/.*\r//' | grep -v '^\s*$' | tail -n "$TAIL_LINES"
  done
} >"$REPORT"

say "Готово"
grep -E '^  .*(OK|ПОМИЛКА|пропущено|пробно)' "$REPORT" | head -20
failed=0
for row in "${results[@]}"; do [[ $row == *"|ПОМИЛКА|"* ]] && failed=1; done
echo
echo "Звіт: $REPORT"
if ((failed)); then
  echo "Щось не вдалося. Що саме — у звіті вище; з ним легко звернутися по допомогу."
else
  echo "Усе пройшло."
fi
exit "$failed"
