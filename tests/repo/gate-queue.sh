#!/usr/bin/env bash
# gate-self-queue: gates run side by side by several agents froze the Mac (2026-11-01),
# so the full gate queues itself behind heavy-run unless it already holds a slot.
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT="$PWD"
fail() { echo "FAIL: $*" >&2; exit 1; }
T="$(mktemp -d "${TMPDIR:-/tmp}/gate-queue.XXXXXX")"
trap 'rm -rf "$T"' EXIT
stub() { # stub <help text>: a heavy-run that lists those options and records a real call
  printf '#!/bin/sh\nif [ "$1" = --help ]; then echo "%s"; exit 0; fi\necho "$@" > "%s/calls"\n' "$1" "$T" > "$T/heavy-run"
  chmod +x "$T/heavy-run"; rm -f "$T/calls"
}
# BASH_ENV (the shell profile) would put the real heavy-run first on PATH.
# CI sets CHECK_NO_FETCHERS for the whole gate job, so each case starts without it.
gate() { env -u HEAVY_RUN_SLOT -u BASH_ENV -u CHECK_NO_FETCHERS "$@" PATH="$T:$PATH" bash scripts/check.sh; }
stub "Usage: heavy-run [--browser] <command...>"
gate
[ "$(cat "$T/calls")" = "--browser $ROOT/scripts/check.sh" ] || fail "the full gate must queue with --browser when heavy-run lists it: $(cat "$T/calls")"
stub "Usage: heavy-run <command...>"
gate
[ "$(cat "$T/calls")" = "$ROOT/scripts/check.sh" ] || fail "the full gate did not rerun through plain heavy-run: $(cat "$T/calls")"
stub "Usage: heavy-run [--browser] <command...>"
gate CHECK_NO_FETCHERS=1
[ "$(cat "$T/calls")" = "$ROOT/scripts/check.sh" ] || fail "a gate without the browser tests must not take the browser limit: $(cat "$T/calls")"
grep -qE '\[ "\$mode" != fast \] && \[ "\$mode" != changed \] && \[ -z "\$\{HEAVY_RUN_SLOT:-\}" \]' scripts/check.sh \
  || fail "fast and changed runs, and runs inside a slot, must skip the queue"
echo "ok the full gate queues itself behind heavy-run"
