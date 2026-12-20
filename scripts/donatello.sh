#!/usr/bin/env bash
# Connects Donatello (donatello.to) to SyrnykCast: donations appear in chat and as on-screen alerts
# (В-395…В-397).
#
#   scripts/donatello.sh            ask for the API key and save it
#   scripts/donatello.sh --off      disconnect Donatello
#
# The key is typed without echo and goes to the server through a pipe, so it never shows on screen,
# in the shell history or in the process list. The server checks it with Donatello and keeps it
# encrypted. The server, the local door and the owner session are found as in scripts/login.
set -uo pipefail

# shellcheck source=lib/session.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib/session.sh"

case "${1:-}" in
  -h | --help)
    say "Використання: scripts/donatello.sh [--off]"
    exit 0 ;;
  "" | --off) ;;
  *) fail "Незрозумілий параметр «$1». Допомога: scripts/donatello.sh --help" ;;
esac

session_start donatello

if [[ ${1:-} == --off ]]; then
  api DELETE /api/v1/admin/donatello
  [[ $STATUS == 200 ]] || fail "Не вдалося відключити Donatello (відповідь $STATUS). $(answer_error)"
  good "Donatello відключено. Нові донати більше не з'являтимуться в чаті й сповіщеннях."
  exit 0
fi

title "Donatello для SyrnykCast"
say "Кожен новий донат з'явиться в чаті рядком «Підтримка» й на екрані етеру сповіщенням."
say ""
say "1. Увійдіть на donatello.to і відкрийте: https://donatello.to/panel/doc-api"
say "2. Скопіюйте токен (ключ API)."
say "3. Вставте його нижче й натисніть Enter. Символи не показуються — так і має бути."
say ""
read -r -s -p "Ключ API Donatello: " KEY || KEY=""
printf '\n'
KEY=${KEY//[[:space:]]/}
[[ -n $KEY ]] || fail "Ключ порожній. Запустіть скрипт ще раз і вставте ключ."

# jq reads the key from stdin, so it is never an argument of any program.
BODY=$(jq -Rn '{token: input}' <<<"$KEY")
unset KEY
api PUT /api/v1/admin/donatello "$BODY"
unset BODY
if [[ $STATUS != 200 ]]; then
  fail "$(answer_error)" "Відповідь сервера: $STATUS. Ключ не збережено."
fi
NICK=$(jq -r '.nickname // empty' "$WORK/answer.json")
PAGE=$(jq -r '.page // empty' "$WORK/answer.json")
good "Donatello підключено${NICK:+: $NICK}."
[[ -n $PAGE ]] && say "   Сторінка для донатів: https://donatello.to/$PAGE"
say ""
say "Вигляд, звук і пороги сповіщення «Підтримка» — у панелі автора: $LOCAL_URL/admin#alerts"
say "Якщо в OBS лишається віджет самого Donatello, там же зніміть позначку «Донати Donatello показувати нашими сповіщеннями»."
