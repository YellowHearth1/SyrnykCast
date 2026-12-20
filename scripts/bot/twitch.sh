#!/usr/bin/env bash
# Connects the Twitch chat bot to SyrnykCast; the steps are in connect.sh.
exec "$(dirname "${BASH_SOURCE[0]}")/connect.sh" twitch "$@"
