# shellcheck shell=bash
# «Опис для ШІ» in the terminal (requirement В-758): when an installation script stops with an
# error or a failed check, it prints a ready description of the problem to paste into an AI
# assistant of the person's choice. The script writes the description; the program itself
# (`syrnykcast ai-report`) removes tokens, keys, passwords, cookies, IP and e-mail addresses and
# the user name in paths, the same rules as on the site. Without the program nothing is printed:
# an uncleaned text is never offered for copying. Nothing is sent anywhere, and the Docker way
# runs the cleaner without a network.
#
# Shared by deploy/container/start.sh and scripts/check-host.sh. Callers may set
#   AI_REPORT_IMAGE    a built SyrnykCast image to clean with when no program is installed.

# The last lines of a log, short enough to paste: the same limits as on the site (ai-report.js).
readonly AI_REPORT_LOG_LINES=20
readonly AI_REPORT_LOG_CHARS=2000

# The words of the first command that can clean a description, in the array AI_REPORT_CLEANER:
# SYRNYKCAST_BIN, `syrnykcast` on the PATH, a build in this repository's target folder, or the
# image in AI_REPORT_IMAGE run without a network. Returns 1 when there is none.
ai_report_find_cleaner() {
  AI_REPORT_CLEANER=()
  local root candidate
  root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
  for candidate in "${SYRNYKCAST_BIN:-}" "$(command -v syrnykcast 2>/dev/null || true)" \
    "$root/target/release/syrnykcast" "$root/target/debug/syrnykcast"; do
    if [[ -n $candidate && -x $candidate ]]; then
      AI_REPORT_CLEANER=("$candidate" ai-report)
      return 0
    fi
  done
  if [[ -n ${AI_REPORT_IMAGE:-} ]] && command -v docker >/dev/null 2>&1 \
    && docker image inspect "$AI_REPORT_IMAGE" >/dev/null 2>&1; then
    AI_REPORT_CLEANER=(docker run --rm -i --network none --entrypoint syrnykcast "$AI_REPORT_IMAGE" ai-report)
    return 0
  fi
  return 1
}

# The last lines of $1, without terminal colours.
ai_report_excerpt() {
  local text
  text=$(printf '%s\n' "$1" | sed $'s/\033\\[[0-9;]*[A-Za-z]//g' | tail -n "$AI_REPORT_LOG_LINES")
  # A negative offset past the start gives nothing in bash, so a short log is kept whole.
  ((${#text} <= AI_REPORT_LOG_CHARS)) || text=${text: -$AI_REPORT_LOG_CHARS}
  printf '%s' "$text"
}

# The description before cleaning. $1 where, $2 what the person is doing, $3 what should happen,
# $4 what happens instead, $5 check results (one per line, "- [Потрібна дія] …"), $6 a log. Any
# of them may be empty.
ai_report_describe() {
  local log
  printf '%s\n\n' "Допоможи розібратися з проблемою під час встановлення мого власного сервера прямих трансляцій SyrnykCast для Linux (його версія — у рядку «Версії» нижче): Rust-сервер за Caddy (HTTPS), відео з OBS через WHIP і до глядачів через WebRTC по одному UDP-порту. Я не адміністратор: пояснюй простими словами, по одному кроку, і перед кожною командою кажи, що вона робить і як її скасувати. Деякі значення нижче прибрано заради безпеки, не проси їх надіслати."
  [[ -z ${1:-} ]] || printf 'Де: %s\n' "$1"
  [[ -z ${2:-} ]] || printf 'Що я намагаюся зробити: %s\n' "$2"
  [[ -z ${3:-} ]] || printf 'Що мало б статися: %s\n' "$3"
  [[ -z ${4:-} ]] || printf 'Що відбувається натомість: %s\n' "$4"
  [[ -z ${5:-} ]] || printf '\nРезультати перевірок:\n%s\n' "$5"
  log=$(ai_report_excerpt "${6:-}")
  [[ -z ${log//[[:space:]]/} ]] || printf '\nУривок журналу:\n%s\n' "$log"
  return 0
}

# Prints the cleaned description between two lines, ready to copy; the arguments are those of
# ai_report_describe. Without a program to clean it, prints one line that says why there is none.
# Never fails, so a script that is already stopping on an error stops on that error.
ai_report_offer() {
  local cleaned
  if ai_report_find_cleaner \
    && cleaned=$(ai_report_describe "$@" | "${AI_REPORT_CLEANER[@]}" 2>/dev/null) \
    && [[ -n $cleaned ]]; then
    printf '\n%s\n%s\n%s\n' \
      '----- Опис для ШІ: скопіюйте все між цими рисками. Токени, ключі, паролі, IP-адреси й пошту прибрано; текст нікуди не надіслано. -----' \
      "$cleaned" \
      '----- Кінець опису для ШІ -----'
  else
    printf '\n%s\n' "Опис цієї проблеми для ШІ з'явиться тут, коли SyrnykCast уже зібрано: секрети й адреси з нього прибирає сама програма, а неочищений текст скрипт не показує."
  fi
  return 0
}
