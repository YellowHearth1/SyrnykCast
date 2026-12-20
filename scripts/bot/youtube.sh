#!/usr/bin/env bash
# Connects the YouTube chat bot to SyrnykCast; the steps are in connect.sh.
exec "$(dirname "${BASH_SOURCE[0]}")/connect.sh" youtube "$@"
