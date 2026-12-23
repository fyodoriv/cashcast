#!/usr/bin/env bash
# Do the fetchers browser tests need to run for this branch? (`scripts/check.sh fast` asks.)
# Exit 0 = run them, 1 = skip them. Prints one plain line either way.
# Inputs they depend on: fetchers/ (code, tests, fixtures, lock file), the check scripts that
# run them. Compared with the merge base of origin/main, plus
# staged, unstaged and untracked files. If the comparison fails, the tests run.
# CHECK_BROWSER_TESTS=1 forces a run.
set -uo pipefail
cd "$(dirname "$0")/.."
where="the full gate and the hosted fetchers job"
if [ "${CHECK_BROWSER_TESTS:-0}" = 1 ]; then echo "browser tests run: CHECK_BROWSER_TESTS=1"; exit 0; fi
base=$(git merge-base HEAD "${BROWSER_INPUTS_BASE:-origin/main}" 2>/dev/null) || base=""
if [ -z "$base" ]; then echo "browser tests run: could not compare with origin/main"; exit 0; fi
tracked=$(git diff --name-only "$base" -- 2>/dev/null) || { echo "browser tests run: could not list the changed files"; exit 0; }
untracked=$(git ls-files --others --exclude-standard 2>/dev/null) || { echo "browser tests run: could not list the changed files"; exit 0; }
changed="$tracked
$untracked"
hits=$(printf '%s\n' "$changed" | grep -E '^(fetchers/|scripts/(check|fetchers-tests|browser-inputs)\.sh$)' | grep -vE '^fetchers/(node_modules|dist)/' | head -3 | tr '\n' ' ')
if [ -n "$hits" ]; then echo "browser tests run: changed ${hits% }"; exit 0; fi
echo "browser tests skipped: nothing under fetchers/ or its check scripts changed since origin/main; they run in $where"
exit 1
