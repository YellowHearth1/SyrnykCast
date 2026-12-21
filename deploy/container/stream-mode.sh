#!/usr/bin/env bash
# Frees the computer for a stream (requirement В-132): stops the Docker containers that are not
# needed while live, waits until the stream is over and starts exactly those containers again.
# SyrnykCast keeps running: in Docker its container is kept, natively the whole Docker service
# can be stopped too.
#
#   deploy/container/stream-mode.sh                       stop every container but SyrnykCast
#   deploy/container/stream-mode.sh --keep "caddy db"     keep these containers running as well
#   deploy/container/stream-mode.sh --whole-docker        SyrnykCast runs natively: stop Docker too
#   deploy/container/stream-mode.sh --dry-run             only print what would be stopped
#
# Press Enter after the stream, or Ctrl+C: either way everything that was stopped starts again.
# The list of stopped containers is also written next to this file (stream-mode.stopped), so
# `deploy/container/stream-mode.sh --restore` brings them back after a crash or a reboot.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

readonly CONTAINER=syrnykcast
readonly STOPPED_LIST=stream-mode.stopped
# Seconds Docker gives a container to finish before it is killed.
readonly STOP_TIMEOUT=20

say() { printf '%s\n' "$*"; }
fail() { say "Помилка: $*" >&2; exit 1; }

keep=("$CONTAINER")
whole_docker=false
dry_run=false
restore_only=false
while (($#)); do
  case "$1" in
    --keep)
      [[ $# -ge 2 ]] || fail "після --keep потрібні назви контейнерів."
      read -r -a extra <<<"$2"
      keep+=("${extra[@]}")
      shift 2
      ;;
    --whole-docker) whole_docker=true; shift ;;
    --dry-run) dry_run=true; shift ;;
    --restore) restore_only=true; shift ;;
    -h | --help) sed -n '2,14p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) fail "невідомий параметр «$1». Підказка: --help." ;;
  esac
done

command -v docker >/dev/null || fail "Docker не встановлено, зупиняти нічого."

# systemctl runs as root through sudo only for the Docker service itself.
docker_service() {
  if [[ $EUID -eq 0 ]]; then systemctl "$1" docker.socket docker.service
  else sudo systemctl "$1" docker.socket docker.service; fi
}

restore() {
  if ! docker info >/dev/null 2>&1; then
    say "Запускаю Docker…"
    docker_service start
  fi
  [[ -s $STOPPED_LIST ]] || { say "Відновлювати нічого."; return 0; }
  local names
  mapfile -t names <"$STOPPED_LIST"
  say "Запускаю назад: ${names[*]}"
  local name failed=()
  for name in "${names[@]}"; do
    docker start "$name" >/dev/null 2>&1 || failed+=("$name")
  done
  if ((${#failed[@]})); then
    say "Не запустилися: ${failed[*]}. Список лишаю в $STOPPED_LIST, спробуйте ще раз із --restore."
    return 1
  fi
  rm -f -- "$STOPPED_LIST"
  say "Усе працює, як до етеру."
}

if [[ $restore_only == true ]]; then
  restore
  exit
fi

[[ -s $STOPPED_LIST ]] && fail "з минулого разу лишився список зупинених контейнерів. Спершу запустіть їх: $0 --restore"
docker info >/dev/null 2>&1 || fail "Docker не відповідає. Можливо, він уже зупинений або вашому користувачу бракує доступу."

if [[ $whole_docker == true ]] && grep -qx "$CONTAINER" < <(docker ps --format '{{.Names}}'); then
  fail "SyrnykCast працює в Docker, тож Docker зупиняти не можна. Запустіть без --whole-docker."
fi

mapfile -t running < <(docker ps --format '{{.Names}}')
to_stop=()
for name in "${running[@]}"; do
  wanted=false
  for kept in "${keep[@]}"; do [[ $name == "$kept" ]] && wanted=true; done
  [[ $wanted == true ]] || to_stop+=("$name")
done

if [[ $dry_run == true ]]; then
  say "Зупинилися б: ${to_stop[*]:-нічого}. Лишилися б: ${keep[*]}."
  [[ $whole_docker == true ]] && say "Потім зупинився б сам Docker."
  exit 0
fi

if ((${#to_stop[@]})); then
  printf '%s\n' "${to_stop[@]}" >"$STOPPED_LIST"
  say "Зупиняю: ${to_stop[*]}"
  docker stop --time "$STOP_TIMEOUT" "${to_stop[@]}" >/dev/null
else
  say "Інших контейнерів не запущено."
fi
trap 'say ""; restore' EXIT
if [[ $whole_docker == true ]]; then
  say "Зупиняю Docker…"
  docker_service stop
fi

say "Комп'ютер готовий до етеру. Після етеру натисніть Enter (або Ctrl+C), і все запуститься знову."
read -r _ || true
