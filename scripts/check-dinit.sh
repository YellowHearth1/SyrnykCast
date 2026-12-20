#!/usr/bin/env bash
# Checks the dinit services with dinit-check without touching the running system.
#
# The package creates the user and the program later, so a temporary copy names the current user
# and an existing program. Everything else, including dependencies, is checked as written.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

if ! command -v dinit-check >/dev/null; then
  echo "dinit-check не встановлено, перевірку служб не виконано." >&2
  exit 2
fi

copy=$(mktemp -d)
trap 'rm -rf "$copy"' EXIT
user=$(id -un)
program=$(type -P true)
for service in deploy/dinit/*; do
  sed -e "s|^run-as = .*|run-as = $user|" -e "s|^logfile-uid = .*|logfile-uid = $user|" \
    -e "s|/usr/bin/syrnykcast|$program|" "$service" > "$copy/$(basename "$service")"
done

directories=(-d "$copy")
for directory in /etc/dinit.d /usr/lib/dinit.d /lib/dinit.d; do
  [[ -d $directory ]] && directories+=(-d "$directory")
done
for service in deploy/dinit/*; do
  name=$(basename "$service")
  if ! output=$(dinit-check "${directories[@]}" "$name" 2>&1); then
    printf '%s\n' "$output" | grep -v '^Checking service' >&2
    echo "Служба $name не пройшла dinit-check." >&2
    exit 1
  fi
  echo "$name: dinit-check без зауважень"
done
