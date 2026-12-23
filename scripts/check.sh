#!/usr/bin/env bash
# The one gate. Agents run it before they say a change is done.
#   scripts/check.sh        full gate: docs, web, engine, repo tests, e2e, parity (once per PR)
#   scripts/check.sh fast   skips e2e and parity (each commit)
#   scripts/check.sh changed  only the tests of the changed files (while fixing; not a gate)
#   scripts/check.sh part NAME  one part of the full gate (hosted CI runs each part as its own step,
#                               so a freeze names its part and keeps the logs before it); NAME is one of
#                               `scripts/check.sh parts`. `scripts/check.sh` runs every part, in order.
#   CHECK_DRY=1 prints each step instead of running it (tests/repo/ci-parts.sh compares the lists).
# Each step's time goes to .metrics/events.jsonl; scripts/metrics.sh reports it.
#
# Fast yet full: a step that passed is skipped while the repo's inputs are
# unchanged (hash of tracked, staged, unstaged, and untracked files, like the
# nx cache). Any change re-runs every step. NO_CACHE=1 forces a full run (do it
# after a tool upgrade). CHECK_OFFLINE=1 skips steps that need the network.
set -euo pipefail
cd "$(dirname "$0")/.."
# A push from a worktree gives its hook GIT_DIR. A test that makes its own repo would
# then change this one (2026-12-22: `git init` in a test set core.bare here).
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
mode="${1:-full}"
# The parts of the full gate, in the order it runs them. .github/workflows/ci.yml has one step
# per part (tests/repo/ci-parts.sh fails when one is missing there).
parts="quick web fetchers engine repo e2e parity"
if [ "$mode" = parts ]; then
  # shellcheck disable=SC2086
  printf '%s\n' $parts; exit 0
fi
only=""
if [ "$mode" = part ]; then
  only="${2:-}"
  case " $parts " in *" $only "*) [ -n "$only" ] ;; *) false ;; esac \
    || { echo "check.sh part: NAME is one of: $parts" >&2; exit 2; }
  mode=full
fi
# wanted NAME: does this run include the part? (all of them unless `part NAME` was asked)
wanted() { [ -z "$only" ] || [ "$only" = "$1" ]; }
[ "${CHECK_DRY:-0}" != 1 ] || HEAVY_RUN_SLOT=dry  # a dry listing runs nothing: no queue
# Queue behind every other heavy run on this Mac (heavy-run, from dotfiles): gates
# run side by side by several agents froze the Mac on 2026-11-01. Inside
# heavy-run HEAVY_RUN_SLOT is set, so the gate queues once. `fast` and `changed` stay unqueued.
if [ "$mode" != fast ] && [ "$mode" != changed ] && [ -z "${HEAVY_RUN_SLOT:-}" ] && command -v heavy-run >/dev/null 2>&1; then
  # The full gate runs the browser tests (unless CHECK_NO_FETCHERS=1): queue it with --browser, so the
  # one-browser-run-at-a-time limit counts it. A heavy-run without the option gets the plain queue.
  queue=(heavy-run)
  if [ "${CHECK_NO_FETCHERS:-0}" != 1 ] && heavy-run --help 2>&1 | grep -q -- '--browser'; then queue+=(--browser); fi
  exec "${queue[@]}" "$PWD/scripts/check.sh" "$@"
fi
# npm (the tasks linter) needs a writable cache; agent sandboxes often block it: a root-owned or read-only ~/.npm breaks npx.
[ -w "$HOME/.npm/_cacache" ] && [ -z "$(find "$HOME/.npm/_cacache" -maxdepth 1 -user 0 2>/dev/null | head -1)" ] \
  || export npm_config_cache="${TMPDIR:-/tmp}/npm-cache"
# Same for corepack (pnpm): it caches under ~/.cache/node.
mkdir -p "${COREPACK_HOME:-$HOME/.cache/node/corepack}" 2>/dev/null && [ -w "${COREPACK_HOME:-$HOME/.cache/node/corepack}" ] \
  || export COREPACK_HOME="${TMPDIR:-/tmp}/corepack"
mkdir -p .metrics/cache

if [ "$mode" = changed ]; then
  # While fixing: only the tests that match the changed files (scripts/changed-tests.sh).
  # The full gate still runs once, right before each commit.
  start=$(date +%s)
  files=()
  while IFS= read -r f; do [ -f "$f" ] && files+=("$f"); done < <( { git diff --name-only HEAD; git ls-files --others --exclude-standard; } | sort -u)
  n=0
  while IFS= read -r t; do
    [ -n "$t" ] || continue
    n=$((n + 1))
    case "$t" in
      engine:lib) cargo test --quiet --manifest-path engine/Cargo.toml --lib ;;
      engine:*) cargo test --quiet --manifest-path engine/Cargo.toml --test "${t#engine:}" ;;
      e2e:*) bash "${t#e2e:}" ;;
      repo:*) bash "${t#repo:}" ;;
    esac
  done < <(scripts/changed-tests.sh ${files[@]+"${files[@]}"})
  [ "$n" -gt 0 ] || echo "check.sh changed: no matching tests"
  echo "check.sh changed: ${#files[@]} changed file(s), $n test target(s) in $(( $(date +%s) - start )) s; run scripts/check.sh before the commit"
  exit 0
fi

key=""
if [ "${NO_CACHE:-0}" != 1 ] && git rev-parse --git-dir >/dev/null 2>&1; then
  key="$( { echo "$mode"; git ls-files -s; git diff;
            git ls-files -z --others --exclude-standard | xargs -0 shasum 2>/dev/null || true; } | shasum | cut -c1-16)"
  # `|| true`: an untracked directory (a nested worktree) makes shasum exit 1, and pipefail ended the gate silently.
fi

step() {
  # step <name> <command...>: run, time, and log one gate step; skip it on a cache hit.
  name="$1"; shift
  if [ "${CHECK_DRY:-0}" = 1 ]; then echo "check.sh: step $name: $*"; return; fi
  if [ -n "$key" ] && [ "$(cat ".metrics/cache/$name" 2>/dev/null)" = "$key" ]; then
    printf '{"ts":"%s","event":"check.step","name":"%s","seconds":0,"ok":true,"cached":true}\n' \
      "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$name" >> .metrics/events.jsonl
    echo "check.sh: $name cached (inputs unchanged)"
    return
  fi
  start=$(date +%s)
  # A start line names the step a hung gate is stuck in (CI keeps no log when a runner dies).
  echo "check.sh: $name started $(date -u +%H:%M:%S)"
  if "$@"; then okv=true; else okv=false; fi
  secs=$(( $(date +%s) - start ))
  printf '{"ts":"%s","event":"check.step","name":"%s","seconds":%s,"ok":%s}\n' \
    "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$name" "$secs" "$okv" >> .metrics/events.jsonl
  [ "$okv" = true ] || { echo "check.sh: step '$name' failed" >&2; exit 1; }
  [ -z "$key" ] || echo "$key" > ".metrics/cache/$name"
}

if wanted quick; then
  step docs scripts/check-docs.sh
  step readiness scripts/public-readiness.sh  # SECURITY.md: may this tree be public?
  if command -v gitleaks >/dev/null 2>&1 && git rev-parse -q --verify HEAD >/dev/null; then
    step secrets gitleaks git --no-banner --redact -l warn --log-opts=-20
  fi
  if [ -f TASKS.md ] && command -v npx >/dev/null 2>&1 && [ "${CHECK_OFFLINE:-0}" != 1 ]; then
    if [ "${CHECK_DRY:-0}" = 1 ] || npx --no-install @tasks-md/lint --help >/dev/null 2>&1 || npm view @tasks-md/lint version >/dev/null 2>&1; then
      step tasks npx -y @tasks-md/lint --require-prereg TASKS.md
    else
      echo "check.sh: tasks lint skipped (offline and not cached)"
    fi
  fi
fi

if wanted web && [ -f web/package.json ] && command -v pnpm >/dev/null 2>&1; then
  [ "${CHECK_DRY:-0}" = 1 ] || [ -d web/node_modules ] || (cd web && pnpm install --frozen-lockfile)
  step web-lint sh -c 'cd web && pnpm -s lint'
  step web-types sh -c 'cd web && pnpm -s typecheck'
  step web-test sh -c 'cd web && pnpm -s test'
  step web-build sh -c 'cd web && pnpm -s build'
fi
# CHECK_NO_FETCHERS=1 skips them: hosted CI runs them in their own job, because
# the engine suite after them froze the GitHub runner (AGENTS.md gotchas, 2026-12-06).
if wanted fetchers && [ -f fetchers/package.json ] && command -v pnpm >/dev/null 2>&1 && [ "${CHECK_NO_FETCHERS:-0}" != 1 ]; then
  # The bank download scripts: types, then their tests on synthetic pages (needs Chrome).
  [ "${CHECK_DRY:-0}" = 1 ] || [ -d fetchers/node_modules ] || (cd fetchers && pnpm install --frozen-lockfile)
  step fetchers-types sh -c 'cd fetchers && pnpm -s typecheck'
  # Tests that start no browser always run. The browser ones run in the full gate, and in `fast`
  # only when an input of theirs changed (scripts/browser-inputs.sh): a push with no fetchers
  # change starts no Chrome (2026-12-22: ten pushes at once, load 396). They wait in the
  # heavy-run queue, one browser run at a time (--browser where heavy-run has it).
  step fetchers-test-plain scripts/fetchers-tests.sh plain
  if [ "$mode" != fast ] || reason=$(scripts/browser-inputs.sh); then
    [ "$mode" = fast ] && echo "check.sh: $reason"
    step fetchers-test scripts/browser-queue.sh "$PWD/scripts/fetchers-tests.sh" browser
  else
    echo "check.sh: $reason"
  fi
fi
if wanted engine && [ -f engine/Cargo.toml ]; then
  step engine cargo test --quiet --manifest-path engine/Cargo.toml
  step knowledge sh -c 'bin/cashcast knowledge check >/dev/null'
fi
if wanted repo; then step repo tests/repo/run.sh; fi

if [ "$mode" != fast ] && wanted e2e; then step e2e scripts/e2e.sh; fi
if [ "$mode" != fast ] && wanted parity; then
  step parity-test tests/parity/harness-test.sh
  step parity scripts/rust-parity.sh  # the app still gives the frozen Python outputs (decision 0010)
fi
if [ -z "$only" ] && [ "${CHECK_EVALS:-0}" = 1 ]; then
  [ -x evals/run.sh ] || { echo "check.sh: CHECK_EVALS=1 but evals/run.sh is missing" >&2; exit 1; }
  # Never cached: the judge cases depend on the local Ollama model, not only on repo files.
  rm -f .metrics/cache/evals
  step evals evals/run.sh
fi
if [ -n "$only" ]; then echo "check.sh: part $only passed"; else echo "check.sh: $mode gate passed"; fi
