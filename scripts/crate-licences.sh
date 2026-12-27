#!/bin/sh
# Collects the licence texts of every crate the server is built from into one file, as their
# licences ask of anyone who hands out the built program. The container build runs it, so a ready
# image carries the texts with it.
#
#   scripts/crate-licences.sh FILE
set -eu
[ $# -eq 1 ] || { sed -n '2,6p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
out=$1
registry=${CARGO_HOME:-$HOME/.cargo}/registry/src
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# «name version licence» of each crate, without this repository's own.
cargo tree --locked -p syrnykcast -e normal,build --prefix none -f '{p}|{l}' \
  | sed 's/ ([^|]*)//; s/ v\([0-9]\)/ \1/' | grep -v '^syrnyk' | sort -u >"$work/crates"

while IFS='|' read -r crate licence; do
  [ -n "$crate" ] || continue
  name=${crate% *} version=${crate##* }
  printf '%s %s: %s\n' "$name" "$version" "$licence" >>"$work/list"
  for text in "$registry"/*/"$name-$version"/LICEN[CS]E* "$registry"/*/"$name-$version"/COPYING* \
    "$registry"/*/"$name-$version"/NOTICE* "$registry"/*/"$name-$version"/UNLICENSE*; do
    [ -f "$text" ] || continue
    # Many crates share a text word for word: it is written once, with the names of all of them.
    sum=$(cksum <"$text" | tr ' ' '-')
    [ -f "$work/text-$sum" ] || cp "$text" "$work/text-$sum"
    printf '%s %s\n' "$name" "$version" >>"$work/names-$sum"
  done
done <"$work/crates"

{
  printf 'SyrnykCast is built from these crates:\n\n'
  cat "$work/list"
  printf '\nA crate that ships no text of its own uses the standard text of the licence named above;\n'
  printf 'the standard texts of MIT and Apache-2.0 are below, with the crates that carry them.\n'
  for text in "$work"/text-*; do
    [ -f "$text" ] || continue
    printf '\n----------------------------------------------------------------------\n'
    sort -u "$work/names-${text##*/text-}" | paste -sd, - | sed 's/,/, /g'
    printf '\n'
    cat "$text"
  done
} >"$out"
