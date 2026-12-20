#!/usr/bin/env bash
# Puts back the default owner and permissions where they differ from what the packages installed
# and where it matters for SyrnykCast (В-339). Checked on 19 November 2026 with
# `pacman -Qkk` and a search for world-writable files in /usr, /etc, /opt, /var/lib, /var/cache, /boot:
#
#   - the root folder `/` has 555 instead of the default 755;
#   - the old `android-sdk` 26.1.1 package (deprecated tools, replaced by
#     `android-sdk-cmdline-tools-latest`) left /opt/android-sdk owned by a user number 777 that
#     does not exist, so neither you nor the Android build could write there.
#
# The other differences pacman reports belong to AUR packages that ship odd modes themselves
# (themes, cuda and the like); none of those files can be changed by other users, so they are left
# alone. Run it as yourself: it shows each step and asks for the sudo password.
set -uo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 1

STAMP=$(date +%Y%m%d-%H%M%S)
mkdir -p logs
LOG="logs/fix-permissions-$STAMP.log"
SDK=/opt/android-sdk

if ((EUID == 0)); then
  echo "Запустіть без sudo, від свого користувача: скрипт сам попросить пароль." >&2
  exit 1
fi

say() { printf '\n\033[1m== %s\033[0m\n' "$1" | tee -a "$LOG"; }
state() {
  {
    echo "Корінь /: $(stat -c '%a %U:%G' /)"
    echo "$SDK: $(stat -c '%a %U:%G' "$SDK" 2>&1)"
    echo "Файлів у $SDK з неіснуючим власником 777: $(find "$SDK" -xdev -uid 777 2>/dev/null | wc -l)"
    # `pacman -Q android-sdk` also answers with a package that only provides the name.
    echo "Старий пакунок android-sdk: $(pacman -Q android-sdk 2>/dev/null | grep '^android-sdk ' || echo 'немає')"
  } | tee -a "$LOG"
}

say "Як зараз"
state

failed=0
if [[ "$(stat -c '%a' /)" != 755 ]]; then
  say "Корінь / → 755, як за замовчуванням"
  sudo chmod 755 / || failed=1
fi

if pacman -Q android-sdk >/dev/null 2>&1; then
  say "Прибрати старий android-sdk 26.1.1"
  echo "Його інструменти застарілі, а /opt/android-sdk тепер дає android-sdk-cmdline-tools-latest. Pacman спитає підтвердження — відповідайте «y»." | tee -a "$LOG"
  sudo pacman -R android-sdk 2>&1 | tee -a "$LOG"
  ((PIPESTATUS[0] == 0)) || failed=1
fi

if [[ -n "$(find "$SDK" -xdev -uid 777 -print -quit 2>/dev/null)" ]]; then
  say "Власник root для того, що в $SDK лишилось з номером 777"
  sudo find "$SDK" -xdev -uid 777 -exec chown root:root {} + || failed=1
fi

say "Як стало"
state
echo
echo "Журнал: $LOG"
if ((failed)); then
  echo "Щось не вдалося. Що саме — у журналі вище."
else
  echo "Готово. Тестовий APK для телефона збирає scripts/android.sh build."
fi
exit "$failed"
