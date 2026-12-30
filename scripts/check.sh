#!/usr/bin/env bash
# Runs every check. A missing optional tool is reported as skipped, never as passed.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

step() { printf '\n== %s\n' "$1"; }
skipped=()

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
  (cd fuzz && for target in chat_text donation_text font_check http_range image_clean msg_envelope page_info rtmp_door site_document viewer_door; do cargo +nightly fuzz build --sanitizer none "$target" || exit 1; done)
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
node --test web-tests/about-tiles.test.mjs web-tests/panel-text.test.mjs web-tests/latency-code.test.mjs web-tests/name-plate.test.mjs web-tests/name-colors.test.mjs web-tests/name-fonts.test.mjs web-tests/sub-steps.test.mjs web-tests/frequent.test.mjs web-tests/look-sync.test.mjs web-tests/favourites-sync.test.mjs web-tests/hidden-packs.test.mjs web-tests/blocked-people.test.mjs web-tests/alert-amount.test.mjs web-tests/alert-message.test.mjs web-tests/studio-health.test.mjs web-tests/quality-steps.test.mjs web-tests/alert-place.test.mjs web-tests/overlay-socket.test.mjs web-tests/service-worker.test.mjs web-tests/reads.test.mjs web-tests/codecs.test.mjs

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
  scripts/check-browser.sh
else
  skipped+=("браузерна перевірка (запустіть із --browser)")
fi

printf '\nУсі виконані перевірки пройдено.\n'
if ((${#skipped[@]})); then printf 'Не виконано: %s\n' "${skipped[*]}"; fi
