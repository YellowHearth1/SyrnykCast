# shellcheck shell=bash
# Whether the disk has room for scripts/check.sh, in plain words.

# Free disk, in GiB, for every check from an empty build folder. On 1.01.2027 that folder passed
# 14 GiB in a fresh copy before the browser tests; the desktop app, the crates and the browsers were
# not measured, hence the room above that.
readonly CHECKS_DISK_GIB=25
# The same when the build folder is already there: only what has changed is built again.
readonly CHECKS_AGAIN_DISK_GIB=5
# Less than this is as good as nothing: a linked test program alone takes more.
readonly FULL_DISK_MIB=512

# Free disk, in kB, where the folder $1 is or will be.
room_kb() {
  local folder=$1
  while [[ ! -d $folder ]]; do folder=$(dirname "$folder"); done
  df -Pk "$folder" | awk 'NR == 2 { print $4 }'
}

# Prints "enough" or "little N", where N is how many GiB the checks take. $1 is the free disk in
# kB, $2 is "yes" when the build folder is already there.
room_verdict() {
  local needed=$CHECKS_DISK_GIB
  if [[ $2 == yes ]]; then needed=$CHECKS_AGAIN_DISK_GIB; fi
  if (($1 >= needed * 1024 * 1024)); then printf 'enough'; else printf 'little %d' "$needed"; fi
}

# True when nothing more fits on the disk: $1 kB are free.
disk_is_full() {
  (($1 < FULL_DISK_MIB * 1024))
}

# A word before the checks; they start anyway.
before_checks() {
  local built=no free verdict
  if [[ -d $1/debug ]]; then built=yes; fi
  free=$(room_kb "$1")
  verdict=$(room_verdict "$free" "$built")
  if [[ $verdict != enough ]]; then
    printf 'На диску вільно %d ГБ, а всі перевірки беруть до %d ГБ. Якщо місце скінчиться, вони зупиняться з помилкою.\n' \
      $((free / 1024 / 1024)) "${verdict#little }"
  fi
}

# A word after a check that failed with the code $1, when the disk may be the cause.
after_failure() {
  if (($1 != 0)) && disk_is_full "$(room_kb "$2")"; then
    printf '\nНа диску не лишилося місця, і помилка вище може бути саме через це. Теку збирання «%s» можна очистити командою: cargo clean\n' "$2" >&2
  fi
}
