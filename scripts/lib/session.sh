#!/usr/bin/env bash
# Shared part of the owner's scripts (scripts/login, scripts/bot): finds the SyrnykCast server
# (Docker container or program), opens an owner session of 15 minutes on this computer's local door
# (`syrnykcast owner-session`) and offers `api METHOD PATH [JSON]` with that session. The session ends
# when the script exits. Secrets never appear on a command line, so other users cannot see them in `ps`.
#
# Use: `source scripts/lib/session.sh`, then `session_start NAME` (NAME goes into the temporary folder).
# shellcheck shell=bash

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
CONTAINER=${SYRNYKCAST_CONTAINER:-syrnykcast}
SESSION_MINUTES=15

if [[ -t 1 ]]; then
  BOLD=$'\033[1m' GREEN=$'\033[32m' RED=$'\033[31m' YELLOW=$'\033[33m' RESET=$'\033[0m'
else
  BOLD='' GREEN='' RED='' YELLOW='' RESET=''
fi

say() { printf '%s\n' "$*"; }
title() { printf '\n%s== %s%s\n' "$BOLD" "$*" "$RESET"; }
good() { printf '%s✓ %s%s\n' "$GREEN" "$*" "$RESET"; }
warn() { printf '%s! %s%s\n' "$YELLOW" "$*" "$RESET"; }
fail() {
  printf '%s✗ %s%s\n' "$RED" "$1" "$RESET" >&2
  shift
  local line
  for line in "$@"; do printf '  %s\n' "$line" >&2; done
  exit 1
}

# Asks a yes/no question; Enter takes the default (y or n).
ask_yes() {
  local answer hint="[Т/н]"
  [[ $2 == n ]] && hint="[т/Н]"
  read -r -p "$1 $hint " answer || answer=""
  answer=${answer,,}
  [[ -z $answer ]] && answer=$2
  [[ $answer == т* || $answer == y* || $answer == так ]]
}


# Opens the session: checks the tools, finds the server and its local door, takes an owner session
# and checks that the panel answers. Sets WORK, TOKEN, LOCAL_URL, MODE and defines server, api and
# answer_error.
session_start() {
  # --- Tools -------------------------------------------------------------------------------------
  missing=()
  for tool in curl jq; do command -v "$tool" >/dev/null || missing+=("$tool"); done
  if ((${#missing[@]})); then
    fail "Бракує програм: ${missing[*]}." "Встановіть їх і запустіть скрипт ще раз:" "sudo pacman -S --needed ${missing[*]}"
  fi

  WORK=$(mktemp -d "${TMPDIR:-/tmp}/syrnykcast-$1.XXXXXX") || fail "Не вдалося створити тимчасову теку."
  TOKEN=""
  LOCAL_URL=""

  # shellcheck disable=SC2329 # called by the EXIT trap below
  end_session() {
    if [[ -n $TOKEN && -n $LOCAL_URL ]]; then
      curl -sS -o /dev/null --max-time 10 -X POST -H "Origin: $LOCAL_URL" \
        -K <(printf 'cookie = "sc_session=%s"\n' "$TOKEN") "$LOCAL_URL/api/v1/logout" 2>/dev/null
    fi
    rm -rf "$WORK"
  }
  trap end_session EXIT

  # --- Where the server is -----------------------------------------------------------------------
  MODE=""
  if command -v docker >/dev/null; then
    if ! names=$(docker ps --format '{{.Names}}' 2>&1); then
      if grep -qi 'permission denied' <<<"$names"; then
        fail "Немає доступу до Docker від вашого користувача." \
          "Запустіть скрипт від того користувача, який керує контейнерами, або через sudo:" \
          "sudo $0"
      fi
    elif grep -qx "$CONTAINER" <<<"$names"; then
      MODE=docker
    fi
  fi
  if [[ -z $MODE ]]; then
    BINARY=${SYRNYKCAST_BIN:-$(command -v syrnykcast || true)}
    [[ -z $BINARY && -x "$ROOT/target/release/syrnykcast" ]] && BINARY="$ROOT/target/release/syrnykcast"
    [[ -n $BINARY ]] || fail "Не знайдено запущеного SyrnykCast." \
      "Контейнера «$CONTAINER» серед запущених немає, і програми syrnykcast на цьому комп'ютері теж." \
      "Якщо сервер у Docker під іншим ім'ям: SYRNYKCAST_CONTAINER=ім'я $0" \
      "Запустіть сервер (docs/guide/install.md) і скрипт ще раз."
    MODE=native
  fi

  server() {
    if [[ $MODE == docker ]]; then
      docker exec "$CONTAINER" syrnykcast "$@" --env
    elif [[ -n ${SYRNYKCAST_CONFIG:-} ]]; then
      "$BINARY" "$@" --config "$SYRNYKCAST_CONFIG"
    else
      "$BINARY" "$@"
    fi
  }

  if [[ -n ${SYRNYKCAST_LOCAL_URL:-} ]]; then
    LOCAL_URL=${SYRNYKCAST_LOCAL_URL%/}
  elif [[ $MODE == docker ]] && published=$(docker port "$CONTAINER" 8081/tcp 2>/dev/null | head -1) && [[ -n $published ]]; then
    LOCAL_URL="http://localhost:${published##*:}"
  else
    LOCAL_URL="http://localhost:8081"
  fi

  title "Підключення до SyrnykCast"
  if [[ $MODE == docker ]]; then say "Сервер: контейнер Docker «$CONTAINER»."; else say "Сервер: програма $BINARY."; fi

  door=$(curl -sS -o /dev/null -w '%{http_code}' --max-time 10 "$LOCAL_URL/healthz" 2>&1) || door="no"
  case "$door" in
    200) good "Локальна адреса власника відповідає: $LOCAL_URL" ;;
    403) fail "Сервер не пускає на $LOCAL_URL." \
      "Локальна адреса приймає лише цей комп'ютер і ім'я localhost або 127.0.0.1." \
      "Якщо контейнер публікує порт інакше, вкажіть адресу: SYRNYKCAST_LOCAL_URL=http://localhost:ПОРТ $0" ;;
    *) fail "Локальна адреса власника $LOCAL_URL не відповідає." \
      "У Docker порт має бути опубліковано лише для цього комп'ютера: \"127.0.0.1:8081:8081\" у docker-compose.yml." \
      "Якщо адреса інша: SYRNYKCAST_LOCAL_URL=http://localhost:ПОРТ $0" ;;
  esac

  if ! TOKEN=$(server owner-session --minutes "$SESSION_MINUTES" 2>"$WORK/session.err"); then
    # Versions before the scripts answer an unknown command with their usage text.
    if grep -q '^Використання:' "$WORK/session.err" && ! grep -q 'owner-session' "$WORK/session.err"; then
      fail "Ця версія SyrnykCast ще не вміє відкривати сеанс для скриптів." \
        "Оновіть сервер (docs/guide/update.md) і запустіть скрипт ще раз."
    fi
    fail "Сервер не видав сеанс власника: $(tr '\n' ' ' <"$WORK/session.err")" \
      "Якщо власника ще немає, спершу пройдіть перший запуск: $LOCAL_URL/setup"
  fi
  TOKEN=$(tail -n 1 <<<"$TOKEN")
  [[ $TOKEN =~ ^[A-Za-z0-9_-]{32,}$ ]] || fail "Сервер відповів не так, як очікувалося, на запит сеансу." \
    "Можливо, це стара версія SyrnykCast без команди owner-session: оновіть її (docs/guide/update.md)."

  # api METHOD PATH [JSON] — sets STATUS and writes the answer to $WORK/answer.json.
  # The body goes through stdin and the cookie through a curl config read from a pipe, so neither
  # shows up in the process list.
  api() {
    local method=$1 path=$2 body=${3-}
    local args=(-sS -o "$WORK/answer.json" -w '%{http_code}' --max-time 40 -X "$method"
      -H "Origin: $LOCAL_URL" -H 'Accept: application/json')
    [[ -n $body ]] && args+=(-H 'Content-Type: application/json' --data-binary @-)
    STATUS=$(printf '%s' "$body" | curl "${args[@]}" -K <(printf 'cookie = "sc_session=%s"\n' "$TOKEN") \
      "$LOCAL_URL$path" 2>"$WORK/curl.err") || STATUS="no"
  }

  answer_error() { jq -r '.error // empty' "$WORK/answer.json" 2>/dev/null; }

  api GET /api/v1/admin/overview
  case "$STATUS" in
    200) ;;
    403) fail "Панель відмовила: $(answer_error)" \
      "Якщо треба ввімкнути двофакторний вхід, зробіть це в панелі: $LOCAL_URL/admin" ;;
    *) fail "Не вдалося прочитати налаштування сервера (відповідь $STATUS). $(answer_error)" ;;
  esac
}
