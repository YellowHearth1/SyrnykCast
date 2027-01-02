#!/usr/bin/env bash
# Runs every check. A missing optional tool is reported as skipped, never as passed.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
# shellcheck source=lib/disk-room.sh
source scripts/lib/disk-room.sh

step() { printf '\n== %s\n' "$1"; }
skipped=()

# Without room on the disk the compiler, the tests and the browsers stop with errors that name
# anything but the disk, so it is said here, and again next to a failure.
before_checks "${CARGO_TARGET_DIR:-target}"
trap 'after_failure "$?" "${CARGO_TARGET_DIR:-target}"' EXIT

step "Форматування"
cargo fmt --all --check

step "Лінтер"
cargo clippy --workspace --all-targets --locked -- -D warnings

step "Тести"
cargo test --workspace --locked

step "Ціль фазингу збирається"
# The fuzz targets (fuzz/, В-714) need the nightly toolchain; building them here keeps them in
# step with the parsers. Fuzzing itself runs by hand, see docs/SECURITY.md.
if cargo +nightly --version >/dev/null 2>&1 && command -v cargo-fuzz >/dev/null; then
  (cd fuzz && for target in chat_text font_check http_range image_clean msg_envelope page_info site_document; do cargo +nightly fuzz build --sanitizer none "$target" || exit 1; done)
else
  skipped+=("збирання цілі фазингу (немає нічного Rust або cargo-fuzz)")
fi

step "Браузерні скрипти"
for file in web/assets/*.js web/assets/locales/*.js web/sw.js; do node --check --input-type=module < "$file"; done
if command -v eslint >/dev/null 2>&1; then
  eslint --no-config-lookup -c web-tests/eslint.config.mjs web/assets/*.js web/assets/locales/*.js web/sw.js apps/syrnykcast-app/ui/*.js web-tests/*.mjs || exit 1
fi

step "Переклади: у кожній мові ключі й змінні англійської (В-744)"
node scripts/locales.mjs
node --test web-tests/locales.test.mjs

step "Словник посібника збігається зі словником сайту"
node scripts/glossary.mjs --check

step "Значки чату збігаються з генератором"
node scripts/badges.mjs --check

step "Код часу для тесту затримки"
node --test web-tests/panel-text.test.mjs web-tests/latency-code.test.mjs web-tests/name-plate.test.mjs web-tests/name-colors.test.mjs web-tests/name-fonts.test.mjs web-tests/sub-steps.test.mjs web-tests/frequent.test.mjs web-tests/look-sync.test.mjs web-tests/favourites-sync.test.mjs web-tests/hidden-packs.test.mjs web-tests/blocked-people.test.mjs web-tests/alert-amount.test.mjs web-tests/studio-health.test.mjs web-tests/quality-steps.test.mjs

step "Скрипти оболонки"
for file in scripts/*.sh scripts/login/*.sh scripts/bot/*.sh scripts/lib/*.sh deploy/container/*.sh; do bash -n "$file"; done
if command -v shellcheck >/dev/null; then shellcheck -x -P SCRIPTDIR scripts/*.sh scripts/login/*.sh scripts/bot/*.sh scripts/lib/*.sh deploy/container/*.sh; else skipped+=("shellcheck"); fi

step "Служби dinit"
if command -v dinit-check >/dev/null; then scripts/check-dinit.sh; else skipped+=("dinit-check"); fi

step "Вразливості залежностей"
if command -v cargo-audit >/dev/null; then cargo audit; else skipped+=("cargo audit"); fi
if command -v cargo-deny >/dev/null; then cargo deny check advisories licenses bans sources; else skipped+=("cargo deny"); fi

step "Застосунок для комп'ютера й Android"
# The app ships the site's Ubuntu Sans files (В-384); a copy that drifts from them fails here.
for font in apps/syrnykcast-app/ui/fonts/*; do cmp -s "$font" "web/assets/fonts/$(basename "$font")" || { echo "Шрифт застосунку відрізняється від сайтового: $font"; exit 1; }; done
# Tauri needs WebKitGTK to build; machines without it, such as CI, report the step as skipped.
if pkg-config --exists webkit2gtk-4.1 2>/dev/null; then
  (cd apps/syrnykcast-app && cargo fmt --check && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked)
  if command -v cargo-deny >/dev/null; then (cd apps/syrnykcast-app && cargo deny check advisories licenses bans sources); else skipped+=("cargo deny для застосунку"); fi
else
  skipped+=("застосунок (немає webkit2gtk-4.1)")
fi

step "Застосунок для Android на Kotlin"
# The rules of the client in plain Kotlin, tested on the JVM (В-775). The Android module itself
# needs the Android SDK and is built with apps/syrnykcast-android/gradlew (docs/APPS-ANDROID.md).
# The first run downloads Kotlin and kotlinx from Maven Central into ~/.gradle.
if command -v gradle >/dev/null && command -v java >/dev/null; then
  (cd apps/syrnykcast-android && gradle --quiet --no-daemon -Psyrnyk.coreOnly=true :core:test)
else
  skipped+=("тести Kotlin для Android (немає gradle або java)")
fi

if [[ "${1:-}" == "--browser" ]]; then
  step "Перевірка в браузері"
  cargo build -p syrnykcast --locked
  # The build may land outside the repository (a `target-dir` in a cargo
  # config); the browser tests must start this very build, not an older one in ./target.
  SYRNYKCAST_BIN="$(cargo metadata --format-version 1 --no-deps --locked | node -e "let text = ''; process.stdin.on('data', (part) => { text += part; }).on('end', () => console.log(JSON.parse(text).target_directory))")/debug/syrnykcast"
  export SYRNYKCAST_BIN
  # WebKitGTK, the engine of the desktop app on Linux, through Ubuntu's webkit2gtk-driver; it
  # needs no browser download, so it runs where Playwright's own builds cannot be fetched.
  if command -v WebKitWebDriver >/dev/null; then
    step "Сторінки сайту у WebKitGTK"
    if [[ -n "${DISPLAY:-}" ]]; then
      (cd web-tests && node webkit-smoke.mjs && node webkit-phone.mjs && node webkit-app.mjs)
    elif command -v xvfb-run >/dev/null; then
      (cd web-tests && xvfb-run -a node webkit-smoke.mjs && xvfb-run -a node webkit-phone.mjs && xvfb-run -a node webkit-app.mjs)
    else
      skipped+=("WebKitGTK (немає екрана X11 і xvfb-run)")
    fi
  else
    skipped+=("WebKitGTK (немає WebKitWebDriver, пакунок webkit2gtk-driver)")
  fi
  # Chromium from Artix keeps WebRTC off UDP whatever Playwright's flags say (its log shows
  # "policy: disable_non_proxied_udp"), so no video ever plays in it. Playwright's own Chromium
  # build plays it; take the newest one installed (`npx playwright install chromium`).
  chromium_bin="${CHROMIUM:-$(compgen -G "$HOME/.cache/ms-playwright/chromium-*/chrome-linux64/chrome" | sort -V | tail -n 1 || true)}"
  if [[ -n "$chromium_bin" && -x "$chromium_bin" ]]; then
    export CHROMIUM="$chromium_bin"
  else
    skipped+=("відео в Chromium (немає збірки Chromium для Playwright, а Chromium з Artix не пускає WebRTC через UDP)")
  fi
  (cd web-tests && npm ci --ignore-scripts --no-audit --no-fund && npm test)
  step "Допуск у чат: студія, пункти правил, анкета й тест"
  (cd web-tests && node chat-admission.mjs)
  step "Сторінка глядача в Chromium"
  (cd web-tests && node browsers.mjs chromium)
  if [[ -n "${CHROMIUM:-}" ]]; then
    step "Картинка в картинці й фонове слухання в Chromium"
    (cd web-tests && node picture-in-picture.mjs)
  fi
  # These two pick Firefox when FIREFOX is set, so the Chromium runs must not inherit it.
  step "Чат на екрані етеру: теми, вимірювання літер, видалення"
  (cd web-tests && env -u FIREFOX node chat-overlay.mjs)
  step "Сповіщення на екрані: літери не наїжджають у жодному ефекті"
  (cd web-tests && env -u FIREFOX node alerts-typography.mjs)
  step "Значки й логотипи заввишки як великі літери імені (В-695)"
  (cd web-tests && env -u FIREFOX node badge-alignment.mjs)
  step "Довгі повідомлення й потік повідомлень: видно все, сторінка не гальмує (В-700, В-701, В-710)"
  (cd web-tests && env -u FIREFOX node long-messages.mjs)
  step "Черга «Схоже на обхід бана», відмова за поштою й вільні ніки (В-702…В-704)"
  (cd web-tests && env -u FIREFOX node ban-evasion.mjs)
  step "Записи етерів: запис, перемотування через частини, картка власника (В-708, В-711)"
  (cd web-tests && env -u FIREFOX node recordings.mjs)
  if [[ -n "${CHROMIUM:-}" ]]; then
    step "Перемотування етеру, кліп і чіткіше збільшення (В-733, В-734)"
    (cd web-tests && env -u FIREFOX node rewind.mjs)
  fi
  step "Конструктор значків у Chromium"
  (cd web-tests && env -u FIREFOX node layout-editor.mjs)
  (cd web-tests && env -u FIREFOX node link-safety.mjs)
  step "Цілі й голосування для OBS, розділ кліпів, смужка цілей у чаті, !кліп і код чату"
  (cd web-tests && env -u FIREFOX node stream-screen.mjs)
  # Playwright drives only its own Firefox build; take the newest one installed.
  firefox_bin="${FIREFOX:-$(compgen -G "$HOME/.cache/ms-playwright/firefox-*/firefox/firefox" | sort -V | tail -n 1 || true)}"
  if [[ -n "$firefox_bin" && -x "$firefox_bin" ]]; then
    step "Сторінка глядача у Firefox"
    (cd web-tests && FIREFOX="$firefox_bin" node browsers.mjs firefox)
    step "Чат на екрані етеру у Firefox"
    (cd web-tests && FIREFOX="$firefox_bin" PORT=18395 node chat-overlay.mjs)
    step "Сповіщення на екрані у Firefox"
    (cd web-tests && FIREFOX="$firefox_bin" node alerts-typography.mjs)
    step "Значки рівно з літерами у Firefox"
    (cd web-tests && FIREFOX="$firefox_bin" node badge-alignment.mjs)
    step "Довгі повідомлення й потік повідомлень у Firefox"
    (cd web-tests && FIREFOX="$firefox_bin" node long-messages.mjs)
    step "Черга «Схоже на обхід бана» у Firefox"
    (cd web-tests && FIREFOX="$firefox_bin" node ban-evasion.mjs)
    step "Записи етерів у Firefox"
    (cd web-tests && FIREFOX="$firefox_bin" node recordings.mjs)
    step "Перемотування етеру, кліп і чіткіше збільшення у Firefox"
    (cd web-tests && FIREFOX="$firefox_bin" node rewind.mjs)
    step "Конструктор значків у Firefox"
    (cd web-tests && FIREFOX="$firefox_bin" PORT=18435 node layout-editor.mjs)
    (cd web-tests && FIREFOX="$firefox_bin" node link-safety.mjs)
    step "Цілі й голосування для OBS, кліпи й чат у Firefox"
    (cd web-tests && FIREFOX="$firefox_bin" node stream-screen.mjs)
    step "Картинка в картинці й фонове слухання у Firefox"
    (cd web-tests && FIREFOX="$firefox_bin" node picture-in-picture.mjs firefox)
  else
    skipped+=("Firefox (немає збірки Firefox для Playwright)")
  fi
else
  skipped+=("браузерна перевірка (запустіть із --browser)")
fi

printf '\nУсі виконані перевірки пройдено.\n'
if ((${#skipped[@]})); then printf 'Не виконано: %s\n' "${skipped[*]}"; fi
