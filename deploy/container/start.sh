#!/usr/bin/env bash
# SyrnykCast in Docker in one command (requirement В-619). Checks Docker and the ports, asks only
# for the domain, builds and starts the containers and opens the first-run page with the setup
# code already in the address, so nothing is copied by hand. Running it again updates the server;
# the data stays in the Docker volume.
#
#   deploy/container/start.sh                      ask for the domain (or take the saved one)
#   deploy/container/start.sh --domain DOMAIN      no question
#   deploy/container/start.sh --no-open            print the address, do not open the browser
#   deploy/container/start.sh --no-memory-check    build even when memory looks too small
#   deploy/container/start.sh --ready VERSION      download a published version instead of building
#   deploy/container/start.sh --from-source        build here again
#
# Settings live in .env next to this file; the script keeps everything else written there. When
# it stops on an error, it prints a description for an AI assistant, cleaned of secrets (В-758).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
# shellcheck source=../../scripts/lib/host-checks.sh
source ../../scripts/lib/host-checks.sh
# shellcheck source=../../scripts/lib/ai-report.sh
source ../../scripts/lib/ai-report.sh

readonly EXAMPLE_DOMAIN=stream.example.ua
# The owner's pages; compose.yaml publishes them on 127.0.0.1 only.
readonly DEFAULT_DOOR_PORT=8081
readonly DEFAULT_MEDIA_PORT=8189
# Free ports are looked for this far above the default.
readonly PORT_TRIES=20
# A first start installs the nudity model and creates the database; on a slow disk that takes a while.
readonly START_WAIT_SECONDS=180
readonly CONTAINER=syrnykcast
# Where published versions lie (docs/RELEASING.md).
readonly READY_IMAGES=ghcr.io/yellowhearth1/syrnykcast
RUN_STARTED=$(date +%s)
readonly RUN_STARTED

if [[ -t 1 ]]; then
  BOLD=$'\033[1m' GREEN=$'\033[32m' RED=$'\033[31m' YELLOW=$'\033[33m' RESET=$'\033[0m'
else
  BOLD='' GREEN='' RED='' YELLOW='' RESET=''
fi
say() { printf '%s\n' "$*"; }
# The step under way and the server's last log lines, for the description of a failure.
step_now="Початок"
server_log=""
title() { step_now=$*; printf '\n%s== %s%s\n' "$BOLD" "$*" "$RESET"; }
good() { printf '%s✓ %s%s\n' "$GREEN" "$*" "$RESET"; }
warn() { printf '%s! %s%s\n' "$YELLOW" "$*" "$RESET"; }
# The first line says what happened, the rest how to fix it; a line starting with "$ " is a command.
# A description for an AI assistant follows.
fail() {
  printf '%s✗ %s%s\n' "$RED" "$1" "$RESET" >&2
  local happened=$1 line
  shift
  (($# == 0)) || happened+=$'\n'"Скрипт радить:"
  for line in "$@"; do
    if [[ $line == '$ '* ]]; then printf '\n    %s\n\n' "${line#'$ '}" >&2; else printf '  %s\n' "$line" >&2; fi
    happened+=$'\n'"  ${line#'$ '}"
  done
  AI_REPORT_IMAGE=$(site_image)
  ai_report_offer "deploy/container/start.sh, крок «$step_now»" \
    "встановити або оновити SyrnykCast у Docker однією командою (deploy/container/start.sh)" \
    "образ зібрано, сервер запущено, і відкривається сторінка першого налаштування" \
    "$happened" "" "$server_log" >&2
  exit 1
}

# The name of the site's image from compose.yaml, or nothing where Docker cannot tell it.
site_image() {
  local image
  # The whole list is read and the first line kept: grep -m would stop reading early (SC2337).
  image=$(docker compose config --images 2>/dev/null | grep -E '^(syrnykcast|.*/syrnykcast):' || true)
  printf '%s' "${image%%$'\n'*}"
}

# A ready command on a line of its own, like the ones `fail` prints.
command_line() { printf '\n    %s\n\n' "$1"; }

# The script has already changed into its own folder, so its path as typed may no longer lead to it.
usage() { sed -n '2,15p' "$(basename "${BASH_SOURCE[0]}")" | sed 's/^# \{0,1\}//'; }

domain=""
# «keep» leaves the choice of the last run, which .env remembers.
ready_image=keep
open_browser=1
memory_check=1
while (($#)); do
  case $1 in
    --domain)
      (($# >= 2)) || fail "Після --domain потрібен домен, наприклад: --domain $EXAMPLE_DOMAIN"
      domain=$2
      shift 2
      ;;
    --no-open) open_browser=0; shift ;;
    --no-memory-check) memory_check=0; shift ;;
    --ready)
      [[ ${2:-} =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] \
        || fail "Після --ready потрібен номер версії, наприклад: --ready 0.1.0" \
          "Які версії вийшли, видно тут: https://github.com/YellowHearth1/SyrnykCast/releases"
      ready_image=$READY_IMAGES:$2
      shift 2
      ;;
    --from-source) ready_image=""; shift ;;
    -h | --help) usage; exit 0 ;;
    *) fail "Невідомий параметр: $1" "Можна: --domain ДОМЕН, --no-open, --no-memory-check, --ready ВЕРСІЯ, --from-source, --help." ;;
  esac
done

# ---- .env ---------------------------------------------------------------------------------------

# The value of KEY in .env, without the quotes Compose allows around it.
env_value() {
  [[ -f .env ]] || return 0
  local value
  value=$(sed -n "s/^$1=//p" .env | tail -n 1)
  value=${value#[\"\']}
  value=${value%[\"\']}
  printf '%s' "$value"
}

# Replaces the line of KEY or adds it, keeping every other line as the person wrote it.
set_env() {
  local key=$1 value=$2 temporary
  # The example's comments explain the less common settings, so a new .env starts from it.
  [[ -f .env ]] || cp .env.example .env
  temporary=$(mktemp .env.XXXXXX)
  if ! awk -v key="$key" -v line="$key=$value" '
      $0 ~ "^" key "=" { if (!done) print line; done = 1; next }
      { print }
      END { if (!done) print line }' .env >"$temporary"; then
    rm -f "$temporary"
    fail "Не вдалося записати $key у файл .env."
  fi
  mv "$temporary" .env
}

# ---- Docker -------------------------------------------------------------------------------------

install_hint() {
  local packages=$1
  if command -v pacman >/dev/null; then
    # Artix with dinit needs the service file too.
    command -v dinitctl >/dev/null && packages+=" docker-dinit"
    printf '$ sudo pacman -S --needed %s' "$packages"
  else
    printf 'Встановіть його за інструкцією для своєї системи: https://docs.docker.com/engine/install/'
  fi
}

service_hint() {
  if command -v dinitctl >/dev/null; then
    printf '$ sudo dinitctl enable dockerd'
  elif command -v systemctl >/dev/null; then
    printf '$ sudo systemctl enable --now docker'
  else
    printf 'Запустіть службу Docker засобами своєї системи й увімкніть її автозапуск.'
  fi
}

check_docker() {
  title "Docker"
  command -v docker >/dev/null \
    || fail "Docker не встановлено." "$(install_hint "docker docker-compose")" "Потім запустіть цю команду ще раз."
  docker compose version >/dev/null 2>&1 \
    || fail "Немає Docker Compose (команди «docker compose»)." "$(install_hint docker-compose)" "Потім запустіть цю команду ще раз."
  local problem
  if ! problem=$(docker info 2>&1 >/dev/null); then
    if [[ $problem == *"permission denied"* ]]; then
      fail "Ваш користувач не має доступу до Docker." \
        "Додайте себе до групи docker:" \
        "\$ sudo usermod -aG docker $USER" \
        "Потім вийдіть із системи й увійдіть знову (або перезавантажте комп'ютер) і запустіть цю команду ще раз."
    fi
    fail "Служба Docker не працює." "Запустіть її й увімкніть автозапуск:" "$(service_hint)" "Потім запустіть цю команду ще раз."
  fi
  good "Docker працює ($(docker version --format '{{.Server.Version}}' 2>/dev/null || echo '?'))."
}

# True while this stack's containers run: their ports are then ours, not someone else's.
stack_running() {
  [[ -n $(docker compose ps --status running -q 2>/dev/null) ]]
}

# ---- Domain -------------------------------------------------------------------------------------

# The same cleaning as the setup wizard: a whole address becomes its domain.
clean_domain() {
  local text=$1
  text=${text//[[:space:]]/}
  text=${text,,}
  text=${text#*://}
  text=${text%%[/?#]*}
  text=${text%%:*}
  text=${text%.}
  printf '%s' "$text"
}

# The rule of `netplan::validate_domain`: ASCII labels, a top-level name of letters or xn--.
valid_domain() {
  local label labels top
  ((${#1} <= 253)) || return 1
  IFS=. read -r -a labels <<<"$1"
  ((${#labels[@]} >= 2)) || return 1
  for label in "${labels[@]}"; do
    [[ $label =~ ^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$ ]] || return 1
  done
  top=${labels[-1]}
  [[ $top =~ ^[a-z]{2,63}$ || $top == xn--* ]]
}

choose_domain() {
  title "Домен"
  local saved
  saved=$(env_value SYRNYKCAST_DOMAIN)
  [[ $saved == "$EXAMPLE_DOMAIN" ]] && saved=""
  if [[ -z $domain && -n $saved ]]; then
    domain=$saved
    say "Домен збережено з минулого разу. Щоб змінити його, запустіть: $0 --domain НОВИЙ-ДОМЕН"
  elif [[ -z $domain && -t 0 ]]; then
    say "Впишіть домен, за яким глядачі відкриватимуть сайт, наприклад $EXAMPLE_DOMAIN."
    say "Можна вставити й повну адресу з https://: зайве скрипт прибере сам."
    read -r -p "Домен: " domain || domain=""
  fi
  domain=$(clean_domain "$domain")
  [[ -n $domain ]] || fail "Потрібен домен сайту." "Запустіть команду ще раз і впишіть його або додайте: --domain $EXAMPLE_DOMAIN" \
    "Щоб спершу спробувати без домену, на одному комп'ютері, скористайтеся способом «Звичайна програма» з посібника: у майстрі є режим «Лише на цьому комп'ютері»."
  [[ $domain != "$EXAMPLE_DOMAIN" ]] || fail "$EXAMPLE_DOMAIN — лише приклад." "Впишіть свій домен."
  if ! valid_domain "$domain"; then
    if [[ $domain == *[![:ascii:]]* ]]; then
      fail "Домен «$domain» написано не латиницею." \
        "Домен кирилицею (наприклад, у зоні .укр) впишіть у вигляді xn--…: так його показує реєстратор."
    fi
    fail "«$domain» не схоже на домен." "Домен складається з латинських літер, цифр, дефісів і крапок, наприклад $EXAMPLE_DOMAIN."
  fi
  good "Домен: $domain"
  check_dns
}

# Whether the domain leads to this computer (host_domain_verdict tells the cases apart).
check_dns() {
  command -v getent >/dev/null || return 0
  local addresses own
  addresses=$(getent ahostsv4 "$domain" 2>/dev/null | awk '{ print $1 }' | sort -u || true)
  own=$(host_public_ipv4s)
  case $(host_domain_verdict "$addresses" "$own") in
    none)
      warn "Домен $domain ще не вказує на жодну адресу."
      say "  У налаштуваннях домену (у реєстратора) додайте запис A з публічною IP-адресою цього сервера${own:+: $(echo "$own" | paste -sd ' ')}."
      say "  Доки його немає, HTTPS-сертифікат не видадуть, а глядачі сайту не відкриють. Перше налаштування працює й так."
      ;;
    private)
      warn "Домен $domain вказує на адресу $(echo "$addresses" | paste -sd ' '), а вона не з інтернету."
      say "  Глядачі ззовні за нею сайту не відкриють. У записі A має бути публічна IP-адреса цього сервера."
      ;;
    elsewhere)
      warn "Домен $domain вказує на $(echo "$addresses" | paste -sd ' '), а в цього сервера адреса $(echo "$own" | paste -sd ' ')."
      say "  У налаштуваннях домену (у реєстратора) змініть запис A на адресу цього сервера. Нова адреса діє за кілька хвилин, зрідка за кілька годин."
      ;;
    here) good "Домен вказує на цей сервер ($(echo "$addresses" | paste -sd ' '))." ;;
    *)
      good "Домен вказує на $(echo "$addresses" | paste -sd ' ')."
      say "  Чи це саме цей комп'ютер, звідси не видно: у нього немає власної публічної адреси (роутер або NAT провайдера)."
      ;;
  esac
}

# ---- Ports --------------------------------------------------------------------------------------

tcp_busy() { [[ -n $(ss -Hltn "sport = :$1" 2>/dev/null) ]]; }
udp_busy() { [[ -n $(ss -Hlun "sport = :$1" 2>/dev/null) ]]; }

video_busy() { udp_busy "$1" || tcp_busy "$1"; }

# Prints the first free port from $2 up; $1 is tcp, udp or video (both).
free_port() {
  local kind=$1 port=$2 last=$(($2 + PORT_TRIES))
  while ((port < last)); do
    if ! "${kind}_busy" "$port"; then
      printf '%s' "$port"
      return 0
    fi
    port=$((port + 1))
  done
  return 1
}

check_ports() {
  title "Порти"
  local http https media door
  http=$(env_value SYRNYKCAST_HTTP_PORT) https=$(env_value SYRNYKCAST_HTTPS_PORT)
  media=$(env_value SYRNYKCAST_MEDIA_PORT) door=$(env_value SYRNYKCAST_LOCAL_PORT)
  http=${http:-80} https=${https:-443} media=${media:-$DEFAULT_MEDIA_PORT} door=${door:-$DEFAULT_DOOR_PORT}
  if ! command -v ss >/dev/null; then
    warn "Немає програми ss (пакунок iproute2), тож зайнятих портів не перевірено."
  elif stack_running; then
    good "SyrnykCast уже працює й тримає свої порти: перезапускаю його з новою версією."
  else
    local web
    for web in "$http" "$https"; do
      if tcp_busy "$web"; then
        fail "Порт TCP $web уже зайнятий іншою програмою на цьому комп'ютері." \
          "Мабуть, тут уже працює вебсервер (Caddy, nginx, Apache) або інший Docker-стек із ним." \
          "Тоді під'єднайте SyrnykCast до нього: docs/CONTAINERS.uk.md, розділ «Наявний стек із Caddy»."
      fi
    done
    # Docker publishes the video port over UDP and, for networks without UDP, over TCP.
    if video_busy "$media"; then
      local other
      other=$(free_port video $((media + 1))) || fail "Не знайшлося вільного порту для відео після $media."
      warn "Порт $media зайнятий іншою програмою: відео піде через $other."
      media=$other
    fi
    if tcp_busy "$door"; then
      local other
      other=$(free_port tcp $((door + 1))) || fail "Не знайшлося вільного порту для сторінок власника після $door."
      warn "Порт $door зайнятий іншою програмою: сторінки власника будуть на $other."
      door=$other
    fi
    good "Порти вільні: TCP $http і $https для сайту, UDP і TCP $media для відео, $door для сторінок власника."
  fi
  MEDIA_PORT=$media HTTP_PORT=$http HTTPS_PORT=$https
  set_env SYRNYKCAST_MEDIA_PORT "$media"
  set_env SYRNYKCAST_LOCAL_PORT "$door"
}

# ---- Start --------------------------------------------------------------------------------------

# A release build needs HOST_BUILD_MEMORY_MIB of RAM and swap together; with less the compiler is
# stopped half-way through by the kernel and Docker reports only a cryptic error after a long wait.
check_memory() {
  ((memory_check)) || return 0
  local memory swap verdict
  memory=$(host_meminfo_kb MemTotal) swap=$(host_meminfo_kb SwapTotal)
  verdict=$(host_memory_verdict "$memory" "$swap")
  [[ $verdict == enough ]] && return 0
  local lines=()
  mapfile -t lines < <(host_swap_commands "${verdict#short }")
  fail "Пам'яті замало для збирання: $((memory / 1024)) МБ оперативної й $((swap / 1024)) МБ swap, а потрібно разом близько $HOST_BUILD_MEMORY_MIB МБ." \
    "Без неї збирання зупиниться на півдорозі. Додайте файл підкачки (swap) на ${verdict#short } ГБ:" \
    "${lines[@]/#/\$ }" \
    "Потім запустіть цю команду ще раз. Файл займе ${verdict#short } ГБ на диску." \
    "Якщо swap додати не можна (так буває на VPS-контейнерах), візьміть тариф із більшою пам'яттю."
}

# The build stage alone takes about 4 GB on top of the Rust image; less than this fails half-way.
readonly NEEDED_FREE_GB=8

check_space() {
  local root free_kb
  root=$(docker info -f '{{.DockerRootDir}}' 2>/dev/null) || return 0
  free_kb=$(df -Pk "$root" 2>/dev/null | awk 'NR == 2 { print $4 }') || return 0
  [[ $free_kb =~ ^[0-9]+$ ]] || return 0
  if ((free_kb < NEEDED_FREE_GB * 1024 * 1024)); then
    fail "На диску з даними Docker ($root) вільно лише $((free_kb / 1024 / 1024)) ГБ, а збиранню потрібно близько $NEEDED_FREE_GB ГБ." \
      "Звільніть місце й запустіть команду ще раз. Старі образи й залишки збирань Docker показує команда:" \
      "\$ docker system df"
  fi
}

# Keeps the image that works now under a second name, so an update can be undone (docs/guide/update.md).
keep_previous_image() {
  local image
  image=$(site_image)
  if [[ -z $image ]] || ! docker image inspect "$image" >/dev/null 2>&1; then return 0; fi
  docker tag "$image" "${image%%:*}:before-update"
  good "Попередню версію збережено як ${image%%:*}:before-update: до неї можна повернутися."
}

# A published version needs no compiler: no swap file, no half an hour, little room on the disk.
start_ready() {
  title "Завантаження й запуск"
  say "Беру готову версію $ready_image."
  docker compose pull "$CONTAINER" \
    || fail "Не вдалося завантажити $ready_image." "Перевірте інтернет і номер версії: https://github.com/YellowHearth1/SyrnykCast/releases" \
      "Або зберіть сервер на цьому комп'ютері:" "\$ deploy/container/start.sh --from-source"
  docker compose up -d --no-build \
    || fail "Docker не зміг запустити SyrnykCast." "Що саме сталося, написано вище. Виправте це й запустіть команду ще раз."
}

start_stack() {
  if [[ $ready_image == keep ]]; then ready_image=$(env_value SYRNYKCAST_IMAGE); else set_env SYRNYKCAST_IMAGE "$ready_image"; fi
  if [[ -n $ready_image ]]; then
    start_ready
    return
  fi
  title "Збирання й запуск"
  check_memory
  check_space
  keep_previous_image
  if [[ -z $(docker compose images -q "$CONTAINER" 2>/dev/null) ]]; then
    say "Перше збирання образу потребує інтернету й триває довго: на звичайному комп'ютері до пів години."
    say "Наступні запуски збирають лише змінене й ідуть швидше."
  fi
  docker compose up -d --build \
    || fail "Docker не зміг зібрати чи запустити SyrnykCast." "Що саме сталося, написано вище. Виправте це й запустіть команду ще раз."
}

show_server_log() {
  say "  Останні рядки журналу сервера:" >&2
  server_log=$(docker compose logs --no-color --tail 30 "$CONTAINER" 2>&1 || true)
  printf '%s\n' "$server_log" >&2
}

wait_until_ready() {
  local waited=0 state
  say "Чекаю, доки сервер запуститься…"
  while ((waited < START_WAIT_SECONDS)); do
    if docker compose exec -T "$CONTAINER" syrnykcast health >/dev/null 2>&1; then
      good "Сервер працює."
      return 0
    fi
    state=$(docker compose ps -a --format '{{.State}}' "$CONTAINER" 2>/dev/null || true)
    if [[ $state == exited || $state == dead || ($state == restarting && waited -gt 10) ]]; then
      show_server_log
      fail "Сервер не запустився." "Причину видно в журналі вище. Виправте її й запустіть команду ще раз."
    fi
    sleep 2
    waited=$((waited + 2))
  done
  show_server_log
  fail "Сервер не відповів за $START_WAIT_SECONDS с." "Подивіться журнал вище або запустіть команду ще раз."
}

# Every update leaves the previous build behind, about 4 GB. Only images the Containerfile marks
# and made before this run go: the current one and the tagged way back stay, nothing else is touched.
forget_old_builds() {
  docker image prune -f --filter "label=org.syrnykcast.build" --filter "until=$RUN_STARTED" >/dev/null 2>&1 || true
}

# Docker opens the ports it publishes past ufw by itself (Docker's documentation, «Packet
# filtering and firewalls»); for firewalld this is not checked, so the commands are shown.
firewall_advice() {
  case $(host_firewall) in
    ufw) good "Брандмауер ufw увімкнено, але порти, які відкриває Docker, він не закриває: правил додавати не треба." ;;
    firewalld)
      say "Працює брандмауер firewalld. Якщо сайт ззовні не відкривається, відкрийте в ньому порти:"
      local line
      while IFS= read -r line; do command_line "$line"; done < <(host_firewalld_commands "$MEDIA_PORT")
      ;;
  esac
}

# The owner's address with the port this computer publishes (compose.yaml tells the server).
owner_address() {
  local link tries=0
  until link=$(docker compose exec -T "$CONTAINER" syrnykcast setup-link 2>/dev/null); do
    tries=$((tries + 1))
    ((tries < 10)) || fail "Сервер не дав адреси першого налаштування." "Запустіть команду ще раз."
    sleep 1
  done
  printf '%s' "$link"
}

open_page() {
  local link=$1
  if ((open_browser)) && ((EUID != 0)) && [[ -n ${WAYLAND_DISPLAY:-}${DISPLAY:-} ]] && command -v xdg-open >/dev/null; then
    xdg-open "$link" >/dev/null 2>&1 &
    return 0
  fi
  return 1
}

finish() {
  local link=$1 port opened=0
  port=${link#http://localhost:}
  port=${port%%/*}
  open_page "$link" && opened=1
  title "Готово"
  if [[ $link == */setup#code=* ]]; then
    if ((opened)); then say "Браузер відкриває сторінку першого налаштування. Код уже вставлено: лишилося ім'я й пароль."
    else say "Відкрийте в браузері на цьому комп'ютері сторінку першого налаштування. Код уже в посиланні: лишиться ім'я й пароль."; fi
  else
    if ((opened)); then say "Власника вже створено. Браузер відкриває налаштування сайту."
    else say "Власника вже створено. Налаштування сайту:"; fi
  fi
  printf '\n    %s%s%s\n\n' "$BOLD" "$link" "$RESET"
  if ((!opened)) && [[ -n ${SSH_CONNECTION:-} ]]; then
    say "Ви працюєте на сервері через SSH, а ця сторінка відкривається лише на ньому самому."
    say "На своєму комп'ютері виконайте команду й відкрийте посилання там:"
    printf '\n    ssh -L %s:localhost:%s %s@%s\n\n' "$port" "$port" "$USER" "$domain"
  fi
  if [[ -n $(host_public_ipv4s) ]]; then
    say "Якщо в панелі провайдера VPS є брандмауер (Firewall, Security group), відкрийте в ньому TCP 80, TCP 443, UDP $MEDIA_PORT і TCP $MEDIA_PORT:"
    say "цей скрипт його не бачить."
  elif [[ $HTTP_PORT == 80 && $HTTPS_PORT == 443 ]]; then
    say "Якщо сервер стоїть удома за роутером, перенаправте на цей комп'ютер TCP 80, TCP 443, UDP $MEDIA_PORT і TCP $MEDIA_PORT."
  else
    say "Якщо сервер стоїть удома за роутером, перенаправте на цей комп'ютер TCP 80 на порт $HTTP_PORT, TCP 443 на $HTTPS_PORT, UDP $MEDIA_PORT і TCP $MEDIA_PORT."
  fi
  firewall_advice
  if ! host_has_gpu; then
    say "Відеокарти на цьому сервері немає: легші якості відео він міг би робити лише процесором, а на недорогому VPS"
    say "його не вистачить. Тож їх робить комп'ютер з OBS (так типово): виберіть в OBS 32.1 або новішому 3 шари"
    say "симулкасту (docs/guide/obs.md, «Кілька якостей»)."
  fi
  say "Сертифікат HTTPS Caddy отримає сам, щойно домен вказуватиме сюди, а порти будуть відкриті."
  say "Потім вимкніть на телефоні Wi-Fi й відкрийте https://$domain/check: сторінка покаже, чи все доступне з інтернету."
}

check_docker
choose_domain
set_env SYRNYKCAST_DOMAIN "$domain"
check_ports
start_stack
wait_until_ready
forget_old_builds
# Not inside the call: a failure in a command substitution would pass an empty address on.
address=$(owner_address)
finish "$address"
