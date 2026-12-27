#!/bin/sh
# Prints what changed in one version, from CHANGELOG.md. Fails when the program or the list of
# changes does not name that version, so a mistyped tag publishes nothing.
#
#   scripts/release-notes.sh 0.1.0
set -eu
cd "$(dirname "$0")/.."
version=${1:?name a version, for example 0.1.0}
built=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
[ "$built" = "$version" ] || { echo "Cargo.toml names version $built, not $version" >&2; exit 1; }
notes=$(awk -v heading="## $version" '
  index($0, "## ") == 1 { inside = ($0 == heading || index($0, heading " ") == 1); next }
  inside { print }' CHANGELOG.md)
[ -n "$(printf '%s' "$notes" | tr -d '[:space:]')" ] || { echo "CHANGELOG.md has no section «## $version»" >&2; exit 1; }
printf '%s\n' "$notes"
