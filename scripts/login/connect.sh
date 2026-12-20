#!/usr/bin/env bash
# Connects one sign-in service to SyrnykCast (requirement В-345).
#
#   scripts/login/connect.sh SERVICE        or the service's own script, e.g. scripts/login/twitch.sh
#
# The script walks the owner through creating a NEW application on the service (never one that
# another site already uses), shows the exact addresses to paste there, then saves and checks the
# keys through the server's local door — the same requests the creator's panel sends, so the panel's
# checks, the audit log and the bot restart all happen as usual.
#
# Where the server is found:
#   - the Docker container "syrnykcast" (another name: SYRNYKCAST_CONTAINER=name);
#   - otherwise the syrnykcast program on this computer (SYRNYKCAST_BIN=path, SYRNYKCAST_CONFIG=file).
# The local door is http://localhost:8081 unless Docker publishes it elsewhere
# (another address: SYRNYKCAST_LOCAL_URL=http://localhost:PORT).
#
# Access: the server hands the script an owner session of 15 minutes (`syrnykcast owner-session`),
# which only works on this computer's local door and is ended when the script exits. Secrets are
# read without echo and never appear on a command line, so other users cannot see them in `ps`.
set -uo pipefail

# shellcheck source=../lib/session.sh
source "$(dirname "${BASH_SOURCE[0]}")/../lib/session.sh"
SERVICES=(twitch google youtube github gitlab codeberg forgejo gitea fluxer)

usage() {
  say "Використання: scripts/login/connect.sh СЕРВІС"
  say "Сервіси: ${SERVICES[*]}"
  say "Steam налаштовувати не треба: він працює без ключів."
}

SERVICE=${1:-}
case "$SERVICE" in
  -h | --help | "") usage; exit 0 ;;
  steam)
    say "Steam працює без ключів: глядач вибирає Steam на сторінці входу й підтверджує акаунт на сайті Steam."
    exit 0
    ;;
esac
known=0
for item in "${SERVICES[@]}"; do [[ $item == "$SERVICE" ]] && known=1; done
((known)) || { usage; fail "Невідомий сервіс «$SERVICE»."; }

session_start login

provider() { jq -r --arg id "$SERVICE" ".providers[] | select(.id == \$id) | $1 // empty" "$WORK/answer.json"; }
SITE_URL=$(jq -r '.site_url' "$WORK/answer.json")
NAME=$(provider .title)
REDIRECT=$(provider .redirect_uri)
LOCAL_REDIRECT=$(provider .local_redirect_uri)
SAVED_ID=$(provider .client_id)
SAVED_BASE=$(provider .base_url)
[[ -n $REDIRECT ]] || fail "Сервер не знає сервісу «$SERVICE». Оновіть SyrnykCast (docs/guide/update.md)."

# --- Safeguards before the service is touched -------------------------------------------------
title "Перевірка адреси сайту"
case "$REDIRECT" in
  https://*) ;;
  http://localhost* | http://127.0.0.1*)
    warn "Сайт працює лише на цьому комп'ютері ($SITE_URL). Входити зможете тільки звідси."
    ;;
  *) fail "Адреса повернення $REDIRECT не починається з https://." \
    "Сервіси входу приймають лише https. Налаштуйте домен і сертифікат: docs/guide/install.md" ;;
esac
if [[ $REDIRECT == https://* ]]; then
  if code=$(curl -sS -o /dev/null -w '%{http_code}' --max-time 15 "$SITE_URL/healthz" 2>"$WORK/site.err"); then
    if [[ $code == 200 ]]; then
      good "Сайт $SITE_URL відкривається, сертифікат дійсний."
    else
      warn "Сайт $SITE_URL відповів кодом $code замість 200. Вхід може не спрацювати, поки сайт не запрацює."
    fi
  else
    reason=$(cat "$WORK/site.err")
    case "$reason" in
      *SSL* | *certificate*) warn "Сертифікат сайту $SITE_URL не приймається: браузер глядача не повернеться з $NAME." \
        "  Перевірте Caddy і запис домену: docs/guide/troubleshooting.md" ;;
      *resolve*) warn "Ім'я ${SITE_URL#https://} не знаходиться в DNS. Перевірте запис A у реєстратора домену." ;;
      *) warn "Сайт $SITE_URL не відкрився з цього комп'ютера ($reason)." \
        "  Перевірте переадресацію портів 80 і 443 на роутері: docs/guide/troubleshooting.md" ;;
    esac
    ask_yes "Продовжити все одно?" n || exit 1
  fi
fi

# --- Steps on the service ---------------------------------------------------------------------
# One numbered list per service, with the values already filled in and the buttons named in
# Ukrainian and English (Twitch shows its console in Ukrainian; Google and the forges often in
# English). The guides in docs/guide/platforms say the same in prose.
title "Як підключити $NAME"
say "Ви створите на $NAME ${BOLD}новий${RESET} застосунок лише для цього сайту й вставите сюди два значення:"
say "Client ID і секрет. Ключі застосунку, яким уже користується інший сайт чи програма, не беріть."

BASE=""
case "$SERVICE" in
  gitlab | codeberg | forgejo | gitea | fluxer)
    default=${SAVED_BASE:-}
    case "$SERVICE" in
      gitlab) hint="Enter — gitlab.com" ;;
      codeberg) hint="Enter — codeberg.org" ;;
      fluxer) hint="Enter — web.fluxer.app" ;;
      *) hint="наприклад https://git.example.ua" ;;
    esac
    [[ -n $default ]] && hint="Enter — $default"
    say
    read -r -p "Адреса вашого сервера $NAME ($hint): " BASE || BASE=""
    BASE=${BASE:-$default}
    BASE=${BASE%/}
    if [[ $SERVICE == forgejo || $SERVICE == gitea ]] && [[ -z $BASE ]]; then fail "Для $NAME потрібна адреса вашого сервера."; fi
    if [[ -n $BASE && $BASE != https://* ]]; then fail "Адреса сервера має починатися з https://, а не «$BASE»."; fi
    ;;
esac

APP_NAME="SyrnykCast ${SITE_URL#*://}"
STEP=0
step() { STEP=$((STEP + 1)); printf '\n%s== Крок %d. %s%s\n' "$BOLD" "$STEP" "$1" "$RESET"; }
act() { printf '   • %s\n' "$*"; }
field() { printf '   • %s: %s%s%s\n' "$1" "$BOLD" "$2" "$RESET"; }
open_page() {
  printf '   %s%s%s\n' "$BOLD" "$1" "$RESET"
  if [[ -n ${DISPLAY:-}${WAYLAND_DISPLAY:-} ]] && command -v xdg-open >/dev/null && ask_yes "   Відкрити в браузері?" y; then
    xdg-open "$1" >/dev/null 2>&1 &
  fi
}
consent_screen() {
  step "Налаштуйте екран згоди"
  open_page "https://console.cloud.google.com/auth/branding"
  act "Угорі має бути вибраний щойно створений проєкт. Натисніть «Get Started» («Почати»)."
  field "App name" "$APP_NAME"
  field "User support email" "ваша пошта"
  field "Audience" "External"
  field "Contact information" "ваша пошта"
  act "Погодьтеся з правилами й натисніть «Create»."
}

QUICK=0
case "$SERVICE" in
  codeberg | forgejo | gitea) QUICK=1 ;;
  gitlab) [[ -n $BASE && $BASE != https://gitlab.com ]] && QUICK=1 ;;
esac
if ((QUICK)); then
  say
  say "Є швидкий спосіб: ви створюєте особистий токен, а сайт сам створює застосунок і зберігає ключі."
  ask_yes "Скористатися швидким способом?" y || QUICK=0
fi

ID_HINT="Client ID"
SECRET_HINT="Client secret"
case "$SERVICE" in
  twitch)
    step "Відкрийте сторінку створення застосунку"
    open_page "https://dev.twitch.tv/console/apps/create"
    act "Увійдіть у Twitch. Якщо Twitch попросить двофакторний вхід, увімкніть його: https://www.twitch.tv/settings/security"
    step "Заповніть форму"
    field "Ім'я (Name)" "$APP_NAME"
    field "URL переспрямування для OAuth (OAuth Redirect URLs)" "$REDIRECT"
    act "Натисніть «Додати» (Add) і в новому полі вставте другу адресу, для бота:"
    printf '     %s%s%s\n' "$BOLD" "$LOCAL_REDIRECT" "$RESET"
    field "Категорія (Category)" "Chat Bot"
    field "Тип клієнта (Client Type)" "Конфіденційно (Confidential)"
    act "Поставте позначку «Я не робот», якщо вона є, і натисніть «Створити» (Create)."
    step "Відкрийте ключі"
    act "У списку застосунків біля нового натисніть «Керувати» (Manage)."
    ID_HINT="«ID клієнта» (Client ID) на цій сторінці"
    SECRET_HINT="натисніть «Новий секрет» (New Secret) і скопіюйте його; новий секрет скасовує попередній"
    ;;
  google)
    step "Створіть окремий проєкт Google Cloud для входу на сайт"
    open_page "https://console.cloud.google.com/projectcreate"
    field "Project name" "SyrnykCast login"
    act "Натисніть «Create». Проєкт бота YouTube не беріть: для входу потрібен окремий."
    consent_screen
    step "Опублікуйте застосунок"
    open_page "https://console.cloud.google.com/auth/audience"
    act "Натисніть «Publish app» і підтвердьте. Без цього ввійти зможуть лише тестові акаунти."
    step "Створіть клієнт"
    open_page "https://console.cloud.google.com/auth/clients"
    act "Натисніть «Create Client»."
    field "Application type" "Web application"
    field "Name" "$APP_NAME"
    act "У «Authorized redirect URIs» натисніть «Add URI» і вставте:"
    printf '     %s%s%s\n' "$BOLD" "$REDIRECT" "$RESET"
    act "Натисніть «Create». Відкриється вікно з ключами: не закривайте його, секрет Google показує лише раз."
    ;;
  youtube)
    step "Створіть окремий проєкт Google Cloud для бота"
    open_page "https://console.cloud.google.com/projectcreate"
    field "Project name" "SyrnykCast bot"
    act "Натисніть «Create». Проєкт для входу глядачів (Google) не беріть: бот має свій."
    step "Увімкніть YouTube Data API v3"
    open_page "https://console.cloud.google.com/apis/library/youtube.googleapis.com"
    act "Натисніть «Enable»."
    consent_screen
    step "Додайте акаунт бота й опублікуйте застосунок"
    open_page "https://console.cloud.google.com/auth/audience"
    act "У блоці «Test users» натисніть «Add users» і впишіть пошту Google-акаунта бота."
    act "Натисніть «Publish app»: у режимі Testing Google скасовує доступ бота через 7 днів."
    act "Попередження, що застосунок не перевірено, для власного бота очікуване."
    step "Створіть клієнт"
    open_page "https://console.cloud.google.com/auth/clients"
    act "Натисніть «Create Client»."
    field "Application type" "Web application"
    field "Name" "$APP_NAME"
    act "У «Authorized redirect URIs» натисніть «Add URI» двічі й вставте обидві адреси:"
    printf '     %s%s%s\n     %s%s%s\n' "$BOLD" "$REDIRECT" "$RESET" "$BOLD" "$LOCAL_REDIRECT" "$RESET"
    act "Натисніть «Create». Відкриється вікно з ключами: не закривайте його, секрет Google показує лише раз."
    ;;
  github)
    step "Відкрийте сторінку нового застосунку"
    open_page "https://github.com/settings/applications/new"
    step "Заповніть форму"
    field "Application name" "$APP_NAME"
    field "Homepage URL" "$SITE_URL"
    field "Authorization callback URL" "$REDIRECT"
    act "«Enable Device Flow» не вмикайте. Натисніть «Register application»."
    ID_HINT="Client ID на сторінці застосунку"
    SECRET_HINT="натисніть «Generate a new client secret» і скопіюйте його; GitHub покаже його лише раз"
    ;;
  gitlab)
    step "Відкрийте застосунки профілю"
    open_page "${BASE:-https://gitlab.com}/-/user_settings/applications"
    act "Натисніть «Add new application»."
    step "Заповніть форму"
    field "Name" "$APP_NAME"
    field "Redirect URI" "$REDIRECT"
    field "Confidential" "увімкнено"
    field "Scopes" "лише read_user"
    act "Натисніть «Save application»."
    ID_HINT="Application ID"
    SECRET_HINT="Secret"
    ;;
  codeberg | forgejo | gitea)
    step "Відкрийте налаштування застосунків"
    open_page "${BASE:-https://codeberg.org}/user/settings/applications"
    if ((QUICK)); then
      step "Створіть токен"
      act "У розділі «Access tokens» натисніть «Generate new token»."
      field "Token name" "$APP_NAME"
      field "Select permissions → user" "Read and write"
      act "Натисніть «Generate token» і скопіюйте токен: він показується лише раз."
    else
      step "Створіть застосунок"
      act "Знайдіть розділ «Manage OAuth2 applications»."
      field "Application name" "$APP_NAME"
      field "Redirect URIs" "$REDIRECT"
      field "Confidential client" "лишіть увімкненим"
      act "Натисніть «Create application»."
    fi
    ;;
  fluxer)
    step "Відкрийте Fluxer"
    open_page "${BASE:-https://web.fluxer.app}"
    act "Натисніть свою аватарку внизу ліворуч → «User Settings» → «Applications»."
    act "Якщо пункту «Applications» немає, увімкніть «Developer Mode» у налаштуваннях."
    step "Створіть застосунок"
    act "Натисніть «New Application»."
    field "Name" "$APP_NAME"
    field "Redirect URI" "$REDIRECT"
    ID_HINT="Application ID"
    SECRET_HINT="Client Secret; його видно лише одразу після створення або після скидання"
    ;;
esac

# Prints what the service said about the keys and remembers it in VERDICT.
VERDICT=""
show_check() {
  local message
  VERDICT=$(jq -r '.verdict // empty' "$1")
  message=$(jq -r '.message // empty' "$1")
  case "$VERDICT" in
    accepted) good "$NAME прийняв ключі. $message" ;;
    wrong_id) warn "$message"; say "  Беріть Client ID зі сторінки саме нового застосунку, повністю." ;;
    wrong_secret) warn "$message"; say "  Створіть новий секрет (New Secret / Reset) і запустіть скрипт ще раз." ;;
    wrong_keys) warn "$message"; say "  Скопіюйте обидва значення ще раз з одного й того самого застосунку." ;;
    wrong_redirect) warn "$message"; say "  Додайте адресу повернення точно так: $REDIRECT" ;;
    "") warn "Сервер не зміг спитати $NAME про ключі. Перевірте вхід вручну (нижче)." ;;
    *) warn "$message" ;;
  esac
}

# --- Quick way: the server creates the application with a personal token ------------------------
QUICK_DONE=0
if ((QUICK)); then
  step "Вставте токен сюди"
  read -r -s -p "   Токен (під час вставлення його не видно): " PERSONAL || PERSONAL=""
  say
  [[ -n $PERSONAL ]] || fail "Токен порожній."
  body=$(TOKEN_VALUE="$PERSONAL" BASE_VALUE="$BASE" jq -n '{token: env.TOKEN_VALUE, base_url: env.BASE_VALUE}')
  PERSONAL=""
  api POST "/api/v1/admin/providers/$SERVICE/create" "$body"
  body=""
  [[ $STATUS == 200 ]] || fail "$NAME не створив застосунок: $(answer_error)" \
    "Перевірте дозволи токена (крок вище) або створіть застосунок вручну: запустіть скрипт ще раз і відповідайте «н»."
  good "Застосунок створено й збережено. Токен сайт не зберігає, його можна видалити в «Access tokens»."
  jq '.check // {}' "$WORK/answer.json" >"$WORK/check.json"
  show_check "$WORK/check.json"
  QUICK_DONE=1
fi

# --- Manual way: the owner pastes the keys ------------------------------------------------------
if ((!QUICK_DONE)); then
  step "Вставте ключі сюди"
  say "   Перше значення — $ID_HINT."
  read -r -p "   Client ID: " CLIENT_ID || CLIENT_ID=""
  CLIENT_ID=$(tr -d '[:space:]' <<<"$CLIENT_ID")
  [[ -n $CLIENT_ID ]] || fail "Client ID порожній."
  say "   Друге значення — секрет: $SECRET_HINT."
  read -r -s -p "   Секрет (під час вставлення його не видно, так і має бути): " CLIENT_SECRET || CLIENT_SECRET=""
  say
  CLIENT_SECRET=$(tr -d '[:space:]' <<<"$CLIENT_SECRET")
  [[ -n $CLIENT_SECRET ]] || fail "Секрет порожній."
  [[ $CLIENT_ID != "$CLIENT_SECRET" ]] || fail "Client ID і секрет однакові: здається, одне значення вставлено двічі."

  if [[ -n $SAVED_ID && $CLIENT_ID == "$SAVED_ID" ]]; then
    warn "Цей Client ID уже збережено в SyrnykCast: це той самий застосунок, а не новий."
    ask_yes "Лише оновити секрет для нього?" n || fail "Створіть новий застосунок і запустіть скрипт ще раз."
  fi
  if [[ $SERVICE == twitch ]]; then
    rusttheater="${XDG_CONFIG_HOME:-$HOME/.config}/obs-studio/plugin_config/rusttheater/config.json"
    if [[ -r $rusttheater ]] && [[ $(jq -r '.twitch.client_id // empty' "$rusttheater" 2>/dev/null) == "$CLIENT_ID" ]]; then
      warn "Цей Client ID належить застосунку RustTheater у вашому OBS."
      say "  Для сайту створіть окремий застосунок: тоді вхід на сайт і нагороди в OBS не заважатимуть одне одному."
      ask_yes "Все одно використати його для сайту?" n || fail "Створіть окремий застосунок і запустіть скрипт ще раз."
    fi
  fi

  body=$(ID_VALUE="$CLIENT_ID" SECRET_VALUE="$CLIENT_SECRET" BASE_VALUE="$BASE" \
    jq -n '{client_id: env.ID_VALUE, client_secret: env.SECRET_VALUE, base_url: env.BASE_VALUE}')
  CLIENT_SECRET=""
  step "Сайт зберігає й перевіряє ключі"
  api PUT "/api/v1/admin/providers/$SERVICE" "$body"
  body=""
  [[ $STATUS == 200 ]] || fail "Сервер не зберіг ключі: $(answer_error)"
  good "Ключі збережено на сервері (зашифровано)."
  [[ $SERVICE == twitch || $SERVICE == youtube ]] && say "  Зв'язок із $NAME для бота й спільного чату перезапущено з новими ключами."

  api POST "/api/v1/admin/providers/$SERVICE/check"
  if [[ $STATUS == 200 ]]; then
    show_check "$WORK/answer.json"
  else
    warn "Перевірка не вдалася: $(answer_error)"
  fi
fi

# --- What to do next ----------------------------------------------------------------------------
if [[ -n $VERDICT && $VERDICT != accepted && $VERDICT != unclear ]]; then
  fail "Ключі $NAME ще не працюють." \
    "Виправте те, що написано вище, і запустіть скрипт ще раз: scripts/login/$SERVICE.sh"
fi
title "Готово. Що далі"
if [[ $SERVICE == youtube ]]; then
  say "YouTube тут потрібен лише боту: підключіть його в панелі, $LOCAL_URL/admin#accounts"
else
  say "Відкрийте в приватному вікні браузера й увійдіть через $NAME:"
  say "  $SITE_URL/auth/start/$SERVICE"
fi
if [[ $SERVICE == twitch ]]; then
  say "Бота й свій канал Twitch підключіть у панелі: $LOCAL_URL/admin#accounts"
fi
say "Якщо щось пішло не так: docs/guide/troubleshooting.md, розділ «Сервіс не приймає ключі»."
