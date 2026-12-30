#!/usr/bin/env bash
# The browser part of the checks: the site's pages in WebKitGTK, Chromium and Firefox, with a real
# server and a real stream. `scripts/check.sh --browser` runs it after everything else; it also runs
# alone. A browser that is not installed is reported as skipped, never as passed.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

step() { printf '\n== %s\n' "$1"; }
skipped=()
failed=()
# Runs one test in web-tests/. A failed one does not stop the rest: the end names them all, and what a
# test itself says it could not check here.
page() {
  local command="$*" log passed=true line
  log="$(mktemp)"
  (cd web-tests && env "$@") 2>&1 | tee "$log" || passed=false
  while IFS= read -r line; do skipped+=("${line#Пропущено: }"); done < <(grep '^Пропущено: ' "$log")
  rm -f "$log"
  $passed && return
  failed+=("${command##*node }")
  case "$command" in
    *FIREFOX=*) failed[-1]+=" (Firefox)" ;;
    *SMOKE_ENGINE=chromium*) failed[-1]+=" (Chromium)" ;;
  esac
  printf '!! Не пройдено: %s\n' "${failed[-1]}"
}

step "Перевірка в браузері"
cargo build -p syrnykcast --locked
# Sends the tests' picture where FFmpeg is older than 8 and cannot publish over WHIP itself.
cargo build -p syrnyk-media --example test_broadcaster --locked
# The build may land outside the repository (a `target-dir` in a cargo
# config); the browser tests must start this very build, not an older one in ./target.
SYRNYKCAST_BIN="$(cargo metadata --format-version 1 --no-deps --locked | node -e "let text = ''; process.stdin.on('data', (part) => { text += part; }).on('end', () => console.log(JSON.parse(text).target_directory))")/debug/syrnykcast"
export SYRNYKCAST_BIN
# WebKitGTK, the engine of the desktop app on Linux, through Ubuntu's webkit2gtk-driver; it
# needs no browser download, so it runs where Playwright's own builds cannot be fetched.
if command -v WebKitWebDriver >/dev/null; then
  step "Сторінки сайту у WebKitGTK"
  if [[ -n "${DISPLAY:-}" ]]; then
    for test in smoke phone app; do page node "webkit-$test.mjs"; done
  elif command -v xvfb-run >/dev/null; then
    for test in smoke phone app; do page xvfb-run -a node "webkit-$test.mjs"; done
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
(cd web-tests && npm ci --ignore-scripts --no-audit --no-fund)
page node e2e.mjs
step "Допуск у чат: студія, пункти правил, анкета й тест"
page node chat-admission.mjs
step "Сторінка глядача в Chromium"
page node browsers.mjs chromium
if [[ -n "${CHROMIUM:-}" ]]; then
  step "Картинка в картинці й фонове слухання в Chromium"
  page node picture-in-picture.mjs
fi
step "Картки панелі, сторінки для OBS і застосунок у Chromium"
for test in smoke phone app; do page SMOKE_ENGINE=chromium node "webkit-$test.mjs"; done
# These two pick Firefox when FIREFOX is set, so the Chromium runs must not inherit it.
step "Чат на екрані етеру: теми, вимірювання літер, видалення"
page -u FIREFOX node chat-overlay.mjs
step "Сповіщення на екрані: літери не наїжджають у жодному ефекті"
page -u FIREFOX node alerts-typography.mjs
step "Значки й логотипи заввишки як великі літери імені (В-695)"
page -u FIREFOX node badge-alignment.mjs
step "Довгі повідомлення й потік повідомлень: видно все, сторінка не гальмує (В-700, В-701, В-710)"
page -u FIREFOX node long-messages.mjs
step "З'єднання, що померло мовчки: чат, написане в ньому, чат і сповіщення для OBS"
page -u FIREFOX node dead-connection.mjs
step "Черга «Схоже на обхід бана», відмова за поштою й вільні ніки (В-702…В-704)"
page -u FIREFOX node ban-evasion.mjs
step "Записи етерів: запис, перемотування через частини, картка власника (В-708, В-711)"
page -u FIREFOX node recordings.mjs
if [[ -n "${CHROMIUM:-}" ]]; then
  step "Перемотування етеру, кліп і чіткіше збільшення (В-733, В-734)"
  page -u FIREFOX node rewind.mjs
  step "Мережа глядача зникла й вернулася з іншою адресою: картинка вертається сама"
  page -u FIREFOX node lost-network.mjs
  step "Мережа глядача не пропускає UDP: відео йде через TCP"
  page -u FIREFOX node without-udp.mjs
fi
step "Конструктор значків у Chromium"
page -u FIREFOX node layout-editor.mjs
page -u FIREFOX node link-safety.mjs
step "Цілі й голосування для OBS, розділ кліпів, смужка цілей у чаті, !кліп і код чату"
page -u FIREFOX node stream-screen.mjs
# Playwright drives only its own Firefox build; take the newest one installed.
firefox_bin="${FIREFOX:-$(compgen -G "$HOME/.cache/ms-playwright/firefox-*/firefox/firefox" | sort -V | tail -n 1 || true)}"
if [[ -n "$firefox_bin" && -x "$firefox_bin" ]]; then
  step "Сторінка глядача у Firefox"
  page FIREFOX="$firefox_bin" node browsers.mjs firefox
  step "Чат на екрані етеру у Firefox"
  page FIREFOX="$firefox_bin" PORT=18395 node chat-overlay.mjs
  step "Сповіщення на екрані у Firefox"
  page FIREFOX="$firefox_bin" node alerts-typography.mjs
  step "Значки рівно з літерами у Firefox"
  page FIREFOX="$firefox_bin" node badge-alignment.mjs
  step "Довгі повідомлення й потік повідомлень у Firefox"
  page FIREFOX="$firefox_bin" node long-messages.mjs
  step "З'єднання, що померло мовчки, у Firefox"
  page FIREFOX="$firefox_bin" node dead-connection.mjs
  step "Черга «Схоже на обхід бана» у Firefox"
  page FIREFOX="$firefox_bin" node ban-evasion.mjs
  step "Записи етерів у Firefox"
  page FIREFOX="$firefox_bin" node recordings.mjs
  step "Перемотування етеру, кліп і чіткіше збільшення у Firefox"
  page FIREFOX="$firefox_bin" node rewind.mjs
  step "Конструктор значків у Firefox"
  page FIREFOX="$firefox_bin" PORT=18435 node layout-editor.mjs
  page FIREFOX="$firefox_bin" node link-safety.mjs
  step "Цілі й голосування для OBS, кліпи й чат у Firefox"
  page FIREFOX="$firefox_bin" node stream-screen.mjs
  step "Картинка в картинці й фонове слухання у Firefox"
  page FIREFOX="$firefox_bin" node picture-in-picture.mjs firefox
  step "Картки панелі, сторінки для OBS і застосунок у Firefox"
  for test in smoke phone app; do page SMOKE_ENGINE=firefox FIREFOX="$firefox_bin" node "webkit-$test.mjs"; done
else
  skipped+=("Firefox (немає збірки Firefox для Playwright)")
fi

if ((${#skipped[@]})); then printf '\nНе виконано:\n'; printf '  %s\n' "${skipped[@]}"; fi
if ((${#failed[@]})); then
  printf '\nНе пройдено в браузері:\n'
  printf '  %s\n' "${failed[@]}"
  exit 1
fi
printf '\nУсі виконані перевірки в браузері пройдено.\n'
