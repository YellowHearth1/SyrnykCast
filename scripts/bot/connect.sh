#!/usr/bin/env bash
# Connects the chat bot of one platform to SyrnykCast, step by step (В-385…В-387).
#
#   scripts/bot/connect.sh twitch      or scripts/bot/twitch.sh
#   scripts/bot/connect.sh twitch --code
#   scripts/bot/connect.sh youtube     or scripts/bot/youtube.sh
#
# Twitch links through the site's own Twitch application when its keys are saved. Without them, or
# with --code, it links with a code on twitch.tv/activate through the shared public SyrnykCast
# application (В-394), when this version of the server has one.
#
# The script opens the same links as «Бот і платформи» in the creator's panel, from this computer's
# local door (services return only to the address written in the application), waits for each
# account to appear on the server and checks the result: the bot is a separate account, never the
# channel's own (requirement В-382), and the chat is connected. Nothing is typed into the script:
# signing in happens on the platform's own page in the browser.
#
# The server, the local door and the owner session are found as in scripts/login (scripts/lib/session.sh).
set -uo pipefail

# shellcheck source=../lib/session.sh
source "$(dirname "${BASH_SOURCE[0]}")/../lib/session.sh"
PLATFORMS=(twitch youtube)
# How long to wait for each sign-in in the browser, seconds.
WAIT_SECONDS=${SYRNYKCAST_BOT_WAIT:-600}
# Two sign-ins of up to WAIT_SECONDS each and the steps between them fit in one owner session.
SESSION_MINUTES=60

usage() {
  say "Використання: scripts/bot/connect.sh ПЛАТФОРМА [--code]"
  say "Платформи: ${PLATFORMS[*]}"
  say "Перед цим збережіть ключі входу: scripts/login/twitch.sh для Twitch, scripts/login/youtube.sh для YouTube."
  say "--code — підключити Twitch кодом на twitch.tv/activate, без власних ключів сайту."
}

PLATFORM=${1:-}
USE_CODE=false
case "$PLATFORM" in
  -h | --help | "") usage; exit 0 ;;
  twitch | youtube) ;;
  *) usage; fail "Невідома платформа «$PLATFORM»." ;;
esac
case "${2:-}" in
  "") ;;
  --code) [[ $PLATFORM == twitch ]] || fail "Кодом підключається лише Twitch."; USE_CODE=true ;;
  *) usage; fail "Незрозумілий параметр «$2»." ;;
esac

session_start bot

STEP=0
step() { STEP=$((STEP + 1)); printf '\n%s== Крок %d. %s%s\n' "$BOLD" "$STEP" "$1" "$RESET"; }
act() { printf '   • %s\n' "$*"; }

# Opens a page in the browser, or prints it when there is no browser here.
open_page() {
  if command -v xdg-open >/dev/null && [[ -n ${DISPLAY:-}${WAYLAND_DISPLAY:-} ]]; then
    xdg-open "$1" >/dev/null 2>&1 &
    act "Відкриваю в браузері: $1"
  else
    act "Відкрийте в браузері на цьому комп'ютері: $1"
  fi
}

overview() { api GET /api/v1/admin/overview; [[ $STATUS == 200 ]]; }
account_login() { jq -r --arg kind "$1" '.accounts[] | select(.kind == $kind) | .login // empty' "$WORK/answer.json"; }
provider_ready() { jq -e --arg id "$1" '.providers[] | select(.id == $id) | (.configured // false) or ((.client_id // "") != "")' "$WORK/answer.json" >/dev/null; }
connection() { jq -r --arg platform "$1" '.connections[] | select(.platform == $platform) | "\(.connected)|\(.detail)"' "$WORK/answer.json"; }

# Waits until the account of this kind is connected (a new login, or another one than before).
# Prints only the login on stdout; messages go to stderr, so $(…) catches the login alone.
wait_for_account() {
  local kind=$1 before=$2 waited=0 login=""
  say "   Чекаю, доки ви підтвердите вхід у браузері (до $((WAIT_SECONDS / 60)) хвилин)…" >&2
  while ((waited < WAIT_SECONDS)); do
    sleep 3
    waited=$((waited + 3))
    overview || continue
    login=$(account_login "$kind")
    if [[ -n $login && $login != "$before" ]]; then
      printf '%s' "$login"
      return 0
    fi
  done
  return 1
}

overview || fail "Не вдалося прочитати налаштування сервера (відповідь $STATUS). $(answer_error)"

# --- Twitch -----------------------------------------------------------------------------------

# Links one Twitch account with a code on twitch.tv/activate. Prints only the login on stdout.
link_with_code() {
  local kind=$1 waited=0 state
  api POST "/api/v1/admin/accounts/$kind/device" '{}'
  [[ $STATUS == 200 ]] || fail "Не вдалося отримати код: $(answer_error)" "Відповідь сервера: $STATUS."
  local code url
  code=$(jq -r '.user_code' "$WORK/answer.json")
  url=$(jq -r '.verification_uri' "$WORK/answer.json")
  {
    open_page "$url"
    act "Перевірте, що на сторінці Twitch цей код, і натисніть «Activate», а потім «Authorize»:"
    printf '\n      %s%s%s\n\n' "$BOLD" "$code" "$RESET"
    say "   Чекаю, доки ви підтвердите код (до $((WAIT_SECONDS / 60)) хвилин)…"
  } >&2
  while ((waited < WAIT_SECONDS)); do
    sleep 3
    waited=$((waited + 3))
    api GET "/api/v1/admin/accounts/$kind/device"
    [[ $STATUS == 200 ]] || continue
    state=$(jq -r '.state // empty' "$WORK/answer.json")
    case $state in
      waiting) ;;
      linked) jq -r '.login' "$WORK/answer.json"; return 0 ;;
      failed) warn "$(jq -r '.reason' "$WORK/answer.json")" >&2; return 1 ;;
      *) return 1 ;;
    esac
  done
  api DELETE "/api/v1/admin/accounts/$kind/device"
  warn "За $((WAIT_SECONDS / 60)) хвилин код так і не підтвердили." >&2
  return 1
}

# Through the site's own Twitch application: the main way, the one that also signs viewers in.
twitch_with_keys() {
  step "Окремий акаунт бота"
  act "Якщо акаунта бота ще немає, зареєструйте його: https://www.twitch.tv/signup"
  act "Назвіть так, як хочете бачити в чаті, наприклад: назва_каналу_bot."
  act "Підтвердьте пошту бота: Twitch не дає писати в чат без підтвердженої пошти."
  ask_yes "Акаунт бота є й пошту підтверджено?" y || fail "Створіть акаунт бота й запустіть скрипт ще раз."

  step "Увійти ботом на Twitch у браузері"
  act "У браузері, де відкрито панель автора, вийдіть зі свого акаунта Twitch і ввійдіть акаунтом бота: https://www.twitch.tv/login"
  act "Панель автора має бути відкрита на цьому комп'ютері: $LOCAL_URL/admin (увійдіть як власник, якщо попросить)."
  ask_yes "Увійшли ботом на Twitch?" y || fail "Увійдіть ботом і запустіть скрипт ще раз."

  step "Дати сайту доступ від імені бота"
  open_page "$LOCAL_URL/auth/link/twitch_bot"
  act "На сторінці Twitch перевірте ім'я вгорі: там має бути акаунт БОТА. Натисніть «Authorize» («Дозволити»)."
  BOT=$(wait_for_account twitch_bot "$BOT_BEFORE") || fail "За $((WAIT_SECONDS / 60)) хвилин бота так і не підключено." \
    "Перевірте, що вхід підтверджено на сторінці Twitch, і запустіть скрипт ще раз."
  if [[ -n $CHANNEL_BEFORE && ${BOT,,} == "${CHANNEL_BEFORE,,}" ]]; then
    fail "Ботом підключено ваш основний акаунт «$BOT»." \
      "Так не можна: бот — окремий акаунт. У панелі автора «Бот і платформи» натисніть «Відключити» біля бота," \
      "увійдіть на Twitch акаунтом бота й запустіть скрипт ще раз."
  fi
  good "Бот підключений: $BOT"

  step "Підключити ваш канал"
  act "Тепер у тому самому браузері вийдіть на Twitch з бота й увійдіть своїм основним акаунтом: https://www.twitch.tv/login"
  ask_yes "Увійшли своїм основним акаунтом?" y || fail "Увійдіть своїм акаунтом і запустіть скрипт ще раз."
  open_page "$LOCAL_URL/auth/link/twitch_broadcaster"
  act "На сторінці Twitch має бути ВАШ канал. Натисніть «Authorize» («Дозволити»)."
  CHANNEL=$(wait_for_account twitch_broadcaster "$CHANNEL_BEFORE") || CHANNEL=$(account_login twitch_broadcaster)
  [[ -n $CHANNEL ]] || fail "Канал так і не підключено. Запустіть скрипт ще раз."
  good "Канал підключений: $CHANNEL"
}

# With a code through the shared public SyrnykCast application: no keys of the site's own.
twitch_with_code() {
  say "Підключення кодом: сайт просить у Twitch код, ви входите на сторінці Twitch і підтверджуєте його."
  say "Ключі сайту не потрібні, а токени Twitch віддає прямо вашому серверу."

  step "Окремий акаунт бота"
  act "Якщо акаунта бота ще немає, зареєструйте його: https://www.twitch.tv/signup"
  act "Підтвердьте пошту бота: Twitch не дає писати в чат без підтвердженої пошти."
  ask_yes "Акаунт бота є й пошту підтверджено?" y || fail "Створіть акаунт бота й запустіть скрипт ще раз."

  step "Ваш канал"
  act "У браузері має бути вхід на Twitch вашим ОСНОВНИМ акаунтом. Якщо ще ні, увійдіть: https://www.twitch.tv/login"
  CHANNEL=$(link_with_code twitch_broadcaster) || fail "Канал не підключено." \
    "Запустіть скрипт ще раз: scripts/bot/twitch.sh --code"
  good "Канал підключений: $CHANNEL"

  step "Бот"
  act "Тепер у браузері вийдіть на Twitch зі свого акаунта й увійдіть акаунтом БОТА: https://www.twitch.tv/login"
  ask_yes "Увійшли ботом?" y || fail "Увійдіть ботом і запустіть скрипт ще раз."
  BOT=$(link_with_code twitch_bot) || fail "Бота не підключено." \
    "Запустіть скрипт ще раз: scripts/bot/twitch.sh --code"
  good "Бот підключений: $BOT"
}

if [[ $PLATFORM == twitch ]]; then
  CODE_READY=false
  jq -e '.twitch_code == true' "$WORK/answer.json" >/dev/null && CODE_READY=true
  if [[ $USE_CODE == true && $CODE_READY == false ]]; then
    fail "Підключення кодом у цій версії сервера недоступне." \
      "Підключіть через власний застосунок: scripts/login/twitch.sh, потім scripts/bot/twitch.sh."
  fi
  if [[ $USE_CODE == false ]] && ! provider_ready twitch; then
    [[ $CODE_READY == true ]] || fail "Ключі входу Twitch ще не збережено на сайті." \
      "Спершу запустіть: scripts/login/twitch.sh — він створить застосунок Twitch для цього сайту." \
      "Потім запустіть цей скрипт ще раз."
    say "Ключів Twitch на сайті немає, тож підключаю кодом. Вхід глядачів через Twitch потребуватиме ключів: scripts/login/twitch.sh."
    USE_CODE=true
  fi
  BOT_BEFORE=$(account_login twitch_bot)
  CHANNEL_BEFORE=$(account_login twitch_broadcaster)
  title "Бот Twitch для SyrnykCast"
  say "Знадобляться два акаунти Twitch: окремий акаунт бота й ваш основний канал."
  say "Ваш основний акаунт ніколи не стає ботом: бот — окремий акаунт, щоб бан чи обмеження бота не зачепили канал."
  [[ -n $BOT_BEFORE ]] && warn "Зараз підключено бота «$BOT_BEFORE». Новий вхід замінить його."

  if [[ $USE_CODE == true ]]; then twitch_with_code; else twitch_with_keys; fi
  if [[ ${BOT,,} == "${CHANNEL,,}" ]]; then
    fail "Канал і бот — один акаунт «$CHANNEL»." \
      "Бот має бути окремим акаунтом. Відключіть одного з них у «Бот і платформи» й підключіть правильний акаунт."
  fi

  step "Зробити бота модератором"
  act "Відкрийте чат свого каналу: https://www.twitch.tv/popout/$CHANNEL/chat"
  act "Напишіть у чаті своїм акаунтом рівно цей рядок і натисніть Enter:"
  printf '\n      %s/mod %s%s\n\n' "$BOLD" "$BOT" "$RESET"
  act "Модератор може писати частіше й не впирається в повільний режим, тож пересилання з інших платформ не губиться."
  ask_yes "Написали /mod $BOT?" y || warn "Без прав модератора бот пересилатиме повільніше. Зробіть це пізніше."

  step "Перевірка"
  sleep 5
  overview || fail "Не вдалося прочитати стан (відповідь $STATUS)."
  IFS='|' read -r connected detail <<<"$(connection twitch)"
  if [[ $connected == true ]]; then
    good "Twitch: $detail"
  else
    warn "Twitch ще не підключився: ${detail:-немає даних}."
    say "   Почекайте хвилину й подивіться «Бот і платформи» → «Стан зв'язку»: $LOCAL_URL/admin#accounts"
  fi
  say ""
  good "Готово. Спільний чат працює: повідомлення з сайту бот пересилає в чат Twitch, а з Twitch — на сайт."
  say "Детальніше й команди бота: docs/guide/bots.md"
  exit 0
fi

# --- YouTube ----------------------------------------------------------------------------------
provider_ready youtube || provider_ready google || fail "Ключі Google для YouTube ще не збережено на сайті." \
  "Спершу запустіть: scripts/login/youtube.sh — він створить застосунок Google для бота YouTube." \
  "Потім запустіть цей скрипт ще раз."
BOT_BEFORE=$(account_login youtube_bot)
title "Бот YouTube для SyrnykCast"
say "Бот YouTube пише в чат ваших етерів і пересилає повідомлення з інших платформ."
say "Найкраще — окремий канал YouTube для бота з правами модератора у вашому чаті."
say "Якщо підключити основний канал, бот писатиме від вашого імені, зате зможе змінювати назву етеру й призначати модераторів."
[[ -n $BOT_BEFORE ]] && warn "Зараз підключено «$BOT_BEFORE». Новий вхід замінить його."

step "Канал бота"
act "Окремий канал можна створити в тому самому акаунті Google: https://www.youtube.com/account → «Додати канал або керувати каналами»."
act "Або ввійдіть у браузері окремим акаунтом Google бота."
ask_yes "Готові?" y || exit 0

step "Дати сайту доступ від імені бота"
act "Панель автора має бути відкрита на цьому комп'ютері: $LOCAL_URL/admin (увійдіть як власник, якщо попросить)."
open_page "$LOCAL_URL/auth/link/youtube_bot"
act "Google спитає, який канал використати: виберіть канал БОТА й дозвольте доступ."
act "Якщо Google попередить, що застосунок не перевірено, натисніть «Додатково» → «Перейти»: це ваш власний застосунок."
BOT=$(wait_for_account youtube_bot "$BOT_BEFORE") || fail "За $((WAIT_SECONDS / 60)) хвилин бота так і не підключено." \
  "Перевірте, що доступ підтверджено на сторінці Google, і запустіть скрипт ще раз."
good "Бот YouTube підключений: $BOT"

step "Модератор у вашому чаті"
act "Якщо бот — окремий канал: у чаті свого етеру натисніть на ім'я бота → «Призначити модератором»."
act "Або в YouTube Studio: «Налаштування» → «Спільнота» → «Модератори» → додайте канал бота."

step "Перевірка"
say "   Бот сам знаходить ваш етер: перевірка йде раз на дві хвилини, коли етер почався."
say "   Квота YouTube — 10 000 одиниць на добу, одне повідомлення бота коштує 20, тож пересилання розтягується на день."
overview && IFS='|' read -r connected detail <<<"$(connection youtube)"
if [[ ${connected:-false} == true ]]; then
  good "YouTube: $detail"
else
  say "   Стан YouTube з'явиться, коли почнеться етер: $LOCAL_URL/admin#accounts"
fi
say ""
good "Готово. Детальніше: docs/guide/bots.md"
