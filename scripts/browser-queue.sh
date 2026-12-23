#!/usr/bin/env bash
# Runs a browser test command in the queue: one browser run at a time on this Mac.
#   scripts/browser-queue.sh <command...>
# Inside a heavy-run slot (HEAVY_RUN_SLOT set) it runs the command directly: never a second wait.
# Otherwise `heavy-run --browser` when heavy-run lists it, plain `heavy-run` when not, and the
# command itself when heavy-run is missing (CI, other computers).
set -euo pipefail
if [ -n "${HEAVY_RUN_SLOT:-}" ] || ! command -v heavy-run >/dev/null 2>&1; then exec "$@"; fi
if heavy-run --help 2>&1 | grep -q -- '--browser'; then exec heavy-run --browser "$@"; fi
exec heavy-run "$@"
