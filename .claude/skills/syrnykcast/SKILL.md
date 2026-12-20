---
name: syrnykcast
description: Use for any work in the SyrnykCast repository. Points to the project instructions, the requirements, the roadmap, the verified facts and the check that must pass.
---

# SyrnykCast

1. Read `AGENTS.md`, then `docs/REQUIREMENTS.md`, `docs/ROADMAP.md`, `docs/RESEARCH.md` and `docs/SECURITY.md`.
2. New work gets a requirement ID (`В-…`, the next free number in `docs/REQUIREMENTS.md`) and a line in
   `docs/ROADMAP.md` before it starts; code and documents refer to that ID.
3. Run `scripts/check.sh` before saying anything is done; add `--browser` when the web interface changed. A step
   the script reports as skipped is not a passed one.
4. Update the user guide (`docs/guide/`) and `docs/ROADMAP.md` with what changed and how it was verified.
