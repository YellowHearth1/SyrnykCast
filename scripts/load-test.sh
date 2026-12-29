#!/usr/bin/env bash
# Measures how many viewers this computer carries (requirement В-706): the chat, the page that
# everybody opens at the same moment and the video relay, each with a growing number of test viewers
# that run on this same computer. Nothing leaves the computer and nothing is changed; it only builds
# the tests and prints the numbers.
#
#   scripts/load-test.sh                    the usual steps: chat 500 and 2000, page 100 and 300,
#                                           video 50 and 200
#   scripts/load-test.sh --chat 5000        other chat steps (several numbers, comma-separated)
#   scripts/load-test.sh --page 50,500      other steps of viewers who open the page at once
#   scripts/load-test.sh --video 100,400    other video steps
#   scripts/load-test.sh --frame 20000      bytes per video frame (10000 ≈ 720p at 2.4 Mbit/s)
#   scripts/load-test.sh --late 20          viewers who join during each video step (10 by default)
#
# The test viewers share the computer with the server, so the numbers are an upper bound of what the
# server itself takes. Run it with OBS and the game closed for the server's own share, or open
# them to see what is left during a stream. It takes about a minute per step after the build.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

chat_steps="500,2000"
page_steps="100,300"
video_steps="50,200"
frame_bytes="10000"
late_viewers="10"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --chat) chat_steps="${2:?--chat needs numbers}"; shift 2 ;;
    --page) page_steps="${2:?--page needs numbers}"; shift 2 ;;
    --video) video_steps="${2:?--video needs numbers}"; shift 2 ;;
    --frame) frame_bytes="${2:?--frame needs a number}"; shift 2 ;;
    --late) late_viewers="${2:?--late needs a number}"; shift 2 ;;
    -h|--help) sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "Unknown option: $1 (see --help)" >&2; exit 2 ;;
  esac
done
for steps in "$chat_steps" "$page_steps" "$video_steps" "$frame_bytes" "$late_viewers"; do
  [[ "$steps" =~ ^[0-9]+(,[0-9]+)*$ ]] || { echo "Numbers only, comma-separated: $steps" >&2; exit 2; }
done

# A step opens one connection per viewer (six per viewer for the page), and the chat test gives each
# fifty viewers their own loopback address; a low limit of open files would stop it early.
page_most="$(tr ',' '\n' <<<"$page_steps" | sort -n | tail -1)"
wanted=$(( $(tr ',' '\n' <<<"$chat_steps,$video_steps,$(( page_most * 6 ))" | sort -n | tail -1) * 2 + 256 ))
if (( $(ulimit -n) < wanted )); then
  ulimit -n "$wanted" 2>/dev/null || echo "The open files limit is $(ulimit -n); steps above $(( $(ulimit -n) / 2 )) viewers may fail. Raise it with: ulimit -n $wanted"
fi

echo "This computer: $(nproc) processor threads, $(awk '/MemTotal/ { printf "%.1f GiB", $2 / 1048576 }' /proc/meminfo) of memory."
echo "Building the tests (release, the first time takes a while)…"
cargo test -q --release --locked -p syrnykcast --test full_path --no-run
cargo test -q --release --locked -p syrnyk-media --test relay_path --no-run

failed=0
IFS=',' read -ra steps <<<"$chat_steps"
for viewers in "${steps[@]}"; do
  echo
  echo "Chat, $viewers viewers: the owner writes 15 messages a second apart."
  if ! SYRNYK_LOAD_VIEWERS="$viewers" cargo test -q --release --locked -p syrnykcast --test full_path \
      -- --ignored --nocapture --exact chat_reaches_many_viewers_quickly 2>&1 \
      | grep -E '^(chat load|process while)|panicked|FAILED'; then
    failed=1
  fi
done
IFS=',' read -ra steps <<<"$page_steps"
for viewers in "${steps[@]}"; do
  echo
  echo "Page, $viewers viewers open it at the same moment, as when a broadcast has just begun."
  if ! SYRNYK_LOAD_VIEWERS="$viewers" cargo test -q --release --locked -p syrnykcast --test full_path \
      -- --ignored --nocapture --exact many_viewers_open_the_page_at_once 2>&1 \
      | grep -E '^(page load|process while)|panicked|FAILED'; then
    failed=1
  fi
done
IFS=',' read -ra steps <<<"$video_steps"
for viewers in "${steps[@]}"; do
  echo
  echo "Video, $viewers viewers: 30 frames a second of $frame_bytes bytes for 10 seconds, a keyframe each second;"
  echo "$late_viewers more viewers join one by one while it runs."
  if ! SYRNYK_LOAD_VIEWERS="$viewers" SYRNYK_LOAD_FRAME_BYTES="$frame_bytes" SYRNYK_LOAD_LATE="$late_viewers" \
      cargo test -q --release --locked -p syrnyk-media --test relay_path -- --ignored --nocapture --exact \
      video_reaches_many_viewers 2>&1 | grep -E 'viewers, [0-9]+ frames|late viewers|panicked|FAILED'; then
    failed=1
  fi
done

cat <<'TEXT'

How to read it: a chat delay under 100 ms at p95 is not noticed by anybody; a page that is there for
the last viewer within two or three seconds is fine, because people really come over a minute or two,
not in one moment; a video step is fine when
the least frames received equals the frames sent, and the relay stays well under 100 % of one core.
A late viewer's first picture within a few hundred milliseconds is not noticed next to the page's own
loading; over the internet the round trips of the connection add to it.
The video relay sends one copy per viewer, so the upload speed of the internet line usually ends
first: 200 viewers of a 720p stream need about 480 Mbit/s. Paste the lines above into a message to
compare computers; they hold no addresses or names.
TEXT
exit "$failed"
