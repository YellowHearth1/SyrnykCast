#!/usr/bin/env bash
# Checks a computer, usually a rented VPS, before SyrnykCast is built on it as a regular program
# (requirement В-756): memory and disk for the build, where the domain leads, the firewall, the
# provider's panel and the video card. Changes nothing; every problem comes with a ready command.
# The Docker way (deploy/container/start.sh) makes the same checks by itself.
#
#   scripts/check-host.sh                         without a domain
#   scripts/check-host.sh --domain DOMAIN         also check where the domain leads
#   scripts/check-host.sh --media-port PORT       another UDP port for video (8189 by default)
#
# Exit code 0: nothing stops the build; 1: memory or disk is too small for it. When a check fails,
# a description for an AI assistant follows, cleaned of secrets and addresses (В-758).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
# shellcheck source=lib/host-checks.sh
source scripts/lib/host-checks.sh
# shellcheck source=lib/ai-report.sh
source scripts/lib/ai-report.sh

if [[ -t 1 ]]; then
  GREEN=$'\033[32m' RED=$'\033[31m' YELLOW=$'\033[33m' RESET=$'\033[0m'
else
  GREEN='' RED='' YELLOW='' RESET=''
fi
say() { printf '%s\n' "$*"; }
good() { printf '%s✓ %s%s\n' "$GREEN" "$*" "$RESET"; }
# Every warning and failure also goes into the description for an AI assistant.
problems=()
warn() { printf '%s! %s%s\n' "$YELLOW" "$*" "$RESET"; problems+=("- [Увага] $*"); }
bad() { printf '%s✗ %s%s\n' "$RED" "$*" "$RESET"; problems+=("- [Потрібна дія] $*"); }
command_line() { printf '\n    %s\n\n' "$1"; }
commands() { local line; while IFS= read -r line; do command_line "$line"; done; }

domain=""
media_port=8189
while (($#)); do
  case $1 in
    --domain) (($# >= 2)) || { bad "Після --domain потрібен домен."; exit 2; }; domain=$2; shift 2 ;;
    --media-port) (($# >= 2)) || { bad "Після --media-port потрібен номер порту."; exit 2; }; media_port=$2; shift 2 ;;
    -h | --help) sed -n '2,12p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) bad "Невідомий параметр: $1. Можна: --domain ДОМЕН, --media-port ПОРТ, --help."; exit 2 ;;
  esac
done
[[ $media_port =~ ^[0-9]+$ ]] || { bad "Порт відео має бути числом."; exit 2; }

blocked=0

memory=$(host_meminfo_kb MemTotal) swap=$(host_meminfo_kb SwapTotal)
verdict=$(host_memory_verdict "$memory" "$swap")
if [[ $verdict == enough ]]; then
  good "Пам'яті для збирання досить: $((memory / 1024)) МБ оперативної й $((swap / 1024)) МБ swap."
else
  blocked=1
  bad "Пам'яті замало для збирання: $((memory / 1024)) МБ оперативної й $((swap / 1024)) МБ swap, а потрібно разом близько $HOST_BUILD_MEMORY_MIB МБ."
  say "  Додайте файл підкачки (swap) на ${verdict#short } ГБ:"
  host_swap_commands "${verdict#short }" | commands
  say "  Якщо swap додати не можна (так буває на VPS-контейнерах), візьміть тариф із більшою пам'яттю."
fi

free_kb=$(df -Pk . | awk 'NR == 2 { print $4 }')
if [[ $free_kb =~ ^[0-9]+$ ]] && host_disk_enough "$free_kb"; then
  good "Місця на диску досить: вільно $((free_kb / 1024 / 1024)) ГБ."
elif [[ $free_kb =~ ^[0-9]+$ ]]; then
  blocked=1
  bad "На диску вільно лише $((free_kb / 1024 / 1024)) ГБ, а збиранню потрібно близько $HOST_BUILD_DISK_GIB ГБ."
  say "  Звільніть місце або візьміть тариф із більшим диском. Що займає місце, покаже команда:"
  command_line "du -xh / 2>/dev/null | sort -h | tail -n 15"
fi

own=$(host_public_ipv4s)
if [[ -n $domain ]]; then
  addresses=$(getent ahostsv4 "$domain" 2>/dev/null | awk '{ print $1 }' | sort -u || true)
  shown=$(echo "$addresses" | paste -sd ' ')
  case $(host_domain_verdict "$addresses" "$own") in
    none) warn "Домен $domain ще не вказує на жодну адресу. У реєстратора додайте запис A з адресою цього сервера${own:+: $(echo "$own" | paste -sd ' ')}." ;;
    private) warn "Домен $domain вказує на $shown, а ця адреса не з інтернету. У записі A має бути публічна адреса сервера." ;;
    elsewhere) warn "Домен $domain вказує на $shown, а в цього сервера адреса $(echo "$own" | paste -sd ' '). Змініть запис A у реєстратора." ;;
    here) good "Домен $domain вказує на цей сервер ($shown)." ;;
    *) good "Домен $domain вказує на $shown. Чи це цей комп'ютер, звідси не видно: власної публічної адреси в нього немає." ;;
  esac
fi

case $(host_firewall) in
  ufw)
    say "Брандмауер ufw увімкнено. Майстер налаштування на кроці «Застосування» сам відкриє в ньому потрібні порти."
    say "  Вручну це такі команди:"
    printf '%s\n' 'sudo ufw allow 80/tcp' 'sudo ufw allow 443/tcp' "sudo ufw allow $media_port/udp" "sudo ufw allow $media_port/tcp" | commands
    ;;
  firewalld)
    say "Брандмауер firewalld працює. Майстер налаштування на кроці «Застосування» сам відкриє в ньому потрібні порти."
    say "  Вручну це такі команди:"
    host_firewalld_commands "$media_port" | commands
    ;;
  *) good "Брандмауера ufw чи firewalld не знайдено; правила nftables чи iptables майстер налаштування додасть сам." ;;
esac

if [[ -n $own ]]; then
  say "Якщо в панелі провайдера VPS є брандмауер (Firewall, Security group), відкрийте в ньому TCP 80, TCP 443, UDP $media_port і TCP $media_port:"
  say "  цей сервер його не бачить, тож перевірити звідси не може."
else
  say "Якщо сервер стоїть удома за роутером, перенаправте на нього TCP 80, TCP 443, UDP $media_port і TCP $media_port."
fi

if host_has_gpu; then
  good "Відеокарту знайдено: сервер зможе й сам робити легші якості відео."
else
  say "Відеокарти немає: легші якості відео сервер міг би робити лише процесором, а на недорогому VPS його не вистачить."
  say "  Тож їх робить комп'ютер з OBS (так типово): виберіть в OBS 32.1 або новішому 3 шари симулкасту"
  say "  (docs/guide/obs.md, розділ «Кілька якостей»)."
fi

if ((${#problems[@]})); then
  ai_report_offer "scripts/check-host.sh: перевірка комп'ютера перед збиранням SyrnykCast" \
    "перевірити комп'ютер (найчастіше орендований VPS), щоб зібрати на ньому SyrnykCast як звичайну програму" \
    "усі перевірки пройдено, можна збирати" \
    "деякі перевірки не пройдено (нижче)" \
    "$(printf '%s\n' "${problems[@]}")"
fi

exit "$blocked"
