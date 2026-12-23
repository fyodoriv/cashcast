#!/usr/bin/env bash
# The fetchers browser tests are skipped when no input changed, and queued when they run
# (owner, 2026-12-22: ten pushes at once started Chrome everywhere; load 396).
# Covers scripts/browser-inputs.sh (change, no change, failed comparison), scripts/browser-queue.sh
# (--browser, plain heavy-run, no heavy-run, inside a slot) and scripts/fetchers-tests.sh (no test dropped).
set -euo pipefail
cd "$(dirname "$0")/../.."
fail() { echo "FAIL: $*" >&2; exit 1; }
T="$(mktemp -d "${TMPDIR:-/tmp}/browser-queue.XXXXXX")"
trap 'rm -rf "$T"' EXIT

# A scratch repo with the script, an origin/main ref and one commit.
R="$T/repo"; mkdir -p "$R/scripts" "$R/fetchers/test" "$R/docs"
cp scripts/browser-inputs.sh "$R/scripts/"
git -C "$R" init -q
git -C "$R" config user.email t@example.com; git -C "$R" config user.name t; git -C "$R" config commit.gpgsign false; git -C "$R" config core.hooksPath /dev/null
echo a > "$R/fetchers/test/a.test.ts"; echo d > "$R/docs/d.md"
git -C "$R" add -A; git -C "$R" commit -q -m base
git -C "$R" update-ref refs/remotes/origin/main HEAD
inputs() { (cd "$R" && env -u CHECK_BROWSER_TESTS bash scripts/browser-inputs.sh); }
expect() { # expect <run|skip> <text> <label>
  local out rc=0; out=$(inputs) || rc=$?
  case "$1" in run) [ "$rc" = 0 ] || fail "$3: expected a run, got: $out" ;; skip) [ "$rc" = 1 ] || fail "$3: expected a skip, got: $out" ;; esac
  case "$out" in *"$2"*) ;; *) fail "$3: line lacks '$2': $out" ;; esac
  [ "$(printf '%s\n' "$out" | wc -l | tr -d ' ')" = 1 ] || fail "$3: more than one line: $out"
}

expect skip "browser tests skipped" "no change"
expect skip "full gate and the hosted fetchers job" "the skip line says where they run"
echo more >> "$R/docs/d.md"; expect skip "browser tests skipped" "an unrelated uncommitted change"
git -C "$R" checkout -q -- docs
echo b >> "$R/fetchers/test/a.test.ts"; expect run "fetchers/test/a.test.ts" "an uncommitted change under fetchers"
git -C "$R" checkout -q -- fetchers
echo n > "$R/fetchers/new.ts"; expect run "fetchers/new.ts" "an untracked file under fetchers"
rm "$R/fetchers/new.ts"
echo l > "$R/fetchers/pnpm-lock.yaml"; git -C "$R" add -A; expect run "fetchers/pnpm-lock.yaml" "a staged lock file"
git -C "$R" commit -q -m lock; expect run "fetchers/pnpm-lock.yaml" "a committed change since the merge base"
git -C "$R" update-ref refs/remotes/origin/main HEAD; expect skip "skipped" "after the base catches up"
echo c >> "$R/scripts/check.sh"; expect run "scripts/check.sh" "a changed check script"
rm "$R/scripts/check.sh"
(cd "$R" && CHECK_BROWSER_TESTS=1 bash scripts/browser-inputs.sh >/dev/null) || fail "CHECK_BROWSER_TESTS=1 must force a run"
out=$(cd "$R" && BROWSER_INPUTS_BASE=origin/missing bash scripts/browser-inputs.sh) || true
case "$out" in "browser tests run: could not compare"*) ;; *) fail "a failed comparison must run the tests: $out" ;; esac
(cd "$R" && BROWSER_INPUTS_BASE=origin/missing bash scripts/browser-inputs.sh >/dev/null) || fail "a failed comparison exited non-zero (skip)"
echo "ok browser inputs: change runs, no change skips, a failed comparison runs"

# The queue: a stub heavy-run records its arguments.
stub() { # stub <help text>: writes $T/bin/heavy-run
  mkdir -p "$T/bin"
  printf '#!/bin/sh\nif [ "$1" = --help ]; then echo "%s"; exit 0; fi\necho "$@" > "%s/calls"\n' "$1" "$T" > "$T/bin/heavy-run"
  chmod +x "$T/bin/heavy-run"; rm -f "$T/calls"
}
queue() { env -u HEAVY_RUN_SLOT -u BASH_ENV PATH="$T/bin:/usr/bin:/bin" bash scripts/browser-queue.sh echo ran; }
stub "Usage: heavy-run [--browser] <command...>"
queue >/dev/null; [ "$(cat "$T/calls")" = "--browser echo ran" ] || fail "heavy-run --browser not used when listed: $(cat "$T/calls")"
stub "Usage: heavy-run <command...>"
queue >/dev/null; [ "$(cat "$T/calls")" = "echo ran" ] || fail "plain heavy-run not used: $(cat "$T/calls")"
rm -rf "$T/bin"; [ "$(queue)" = ran ] || fail "the command did not run directly without heavy-run"
stub "Usage: heavy-run [--browser] <command...>"
out=$(env HEAVY_RUN_SLOT=1 PATH="$T/bin:/usr/bin:/bin" bash scripts/browser-queue.sh echo ran)
[ "$out" = ran ] && [ ! -e "$T/calls" ] || fail "a second wait started inside a heavy-run slot"
echo "ok browser queue: --browser, plain heavy-run, direct, never nested"

# Plain + browser = all test files; nothing is dropped.
all=$(ls fetchers/test/*.test.ts | sed 's#^fetchers/##' | sort)
split=$( { scripts/fetchers-tests.sh list plain; scripts/fetchers-tests.sh list browser; } | sort)
[ "$all" = "$split" ] || fail "plain + browser differ from the test files"
scripts/fetchers-tests.sh list browser | grep -q 'cli.test.ts' || fail "cli.test.ts starts Chrome: it is a browser test"
# check.sh: fast asks browser-inputs, the full gate always runs the browser set, both queued.
grep -q 'scripts/browser-inputs.sh' scripts/check.sh && grep -q 'browser-queue.sh' scripts/check.sh || fail "check.sh must use browser-inputs.sh and browser-queue.sh"
grep -q '"$mode" != fast \] || reason=' scripts/check.sh || fail "the full gate must run the browser tests"
echo "ok fetchers tests: plain + browser = every test file; the gate uses the skip rule and the queue"
