#!/usr/bin/env bash
# Connects the YouTube bot to SyrnykCast with a new application of its own; the steps are in connect.sh.
exec "$(dirname "${BASH_SOURCE[0]}")/connect.sh" youtube "$@"
