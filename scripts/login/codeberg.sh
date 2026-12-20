#!/usr/bin/env bash
# Connects Codeberg sign-in to SyrnykCast with a new application of its own; the steps are in connect.sh.
exec "$(dirname "${BASH_SOURCE[0]}")/connect.sh" codeberg "$@"
