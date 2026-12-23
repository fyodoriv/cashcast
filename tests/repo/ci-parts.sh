#!/usr/bin/env bash
# ci-parts: hosted CI runs the gate as one step per part (scripts/ci-part.sh NAME), so a freeze
# names its part. This test fails when a part of scripts/check.sh has no step in ci.yml, when
# ci.yml names a part check.sh does not have, or when the parts together skip or repeat a check.
set -euo pipefail
cd "$(dirname "$0")/../.."
fail() { echo "FAIL: $*" >&2; exit 1; }
ci=.github/workflows/ci.yml
[ -f "$ci" ] || fail "$ci is missing"

# A dry run lists the steps a run would take; no step runs and nothing queues.
steps() { env -u BASH_ENV CHECK_DRY=1 CHECK_NO_FETCHERS="${NOFETCH:-0}" bash scripts/check.sh "$@" | sed -n 's/^check.sh: step \([^:]*\):.*/\1/p'; }

quick="$(steps part quick)"
grep -qx 'task-backend' <<< "$quick" || fail "quick gate must check the task backend"

parts="$(bash scripts/check.sh parts)"
[ -n "$parts" ] || fail "check.sh lists no parts"

# 1. Every part has a step in ci.yml, and ci.yml names no part that does not exist.
for p in $parts; do
  grep -qE "^[[:space:]]+run: scripts/ci-part\.sh $p[[:space:]]*$" "$ci" \
    || fail "part '$p' of scripts/check.sh has no step 'run: scripts/ci-part.sh $p' in $ci"
done
for named in $(sed -n 's/^[[:space:]]*run: scripts\/ci-part\.sh \([a-z0-9-]*\).*/\1/p' "$ci"); do
  grep -qx "$named" <<< "$parts" || fail "$ci runs part '$named', which scripts/check.sh does not have"
done
echo "ok every part of scripts/check.sh has a step in ci.yml: $(echo $parts)"

# 2. The parts, run one after the other, are the full gate: the same steps, in the same order,
#    each once (so splitting it cannot drop a check). The fetchers part is off in the gate job.
for nofetch in 0 1; do
  full="$(NOFETCH=$nofetch steps)"
  joined=""
  for p in $parts; do joined="$joined$(NOFETCH=$nofetch steps part "$p")"$'\n'; done
  joined="$(echo "$joined" | grep -v '^$')"
  [ "$full" = "$joined" ] || fail "the parts do not add up to the full gate (CHECK_NO_FETCHERS=$nofetch):
full:  $(echo $full)
parts: $(echo $joined)"
  dup="$(echo "$full" | sort | uniq -d)"
  [ -z "$dup" ] || fail "a step runs twice: $dup"
done
echo "ok the parts together are the full gate, each step once: $(NOFETCH=0 steps | tr '\n' ' ')"

# 3. The gate job leaves the fetchers part to its own job (a freeze, see the gotcha); that job runs it.
gate_job="$(awk '/^  gate:/{on=1;next} /^  [a-z-]+:/{on=0} on' "$ci")"
fetchers_job="$(awk '/^  fetchers:/{on=1;next} /^  [a-z-]+:/{on=0} on' "$ci")"
grep -q 'CHECK_NO_FETCHERS: "1"' <<< "$gate_job" || fail "the gate job must set CHECK_NO_FETCHERS=1"
grep -q 'ci-part.sh fetchers' <<< "$fetchers_job" || fail "the fetchers job must run 'scripts/ci-part.sh fetchers'"
grep -q 'ci-part.sh fetchers' <<< "$gate_job" && fail "the gate job must not run the fetchers part"
for p in $parts; do
  [ "$p" = fetchers ] && continue
  grep -q "ci-part.sh $p\$" <<< "$gate_job" || fail "the gate job has no step for part '$p'"
done
echo "ok the gate job runs every part but fetchers, the fetchers job runs fetchers"

# 4. The runner script keeps its limits: a memory limit with no swap and a time limit.
grep -q 'MemoryMax=' scripts/ci-part.sh && grep -q 'MemorySwapMax=0' scripts/ci-part.sh \
  || fail "scripts/ci-part.sh must run the part under a memory limit with no swap"
grep -q 'CI_PART_MINUTES' scripts/ci-part.sh || fail "scripts/ci-part.sh must have a time limit"
echo "ok ci-part.sh limits memory and time"

# The quick gate can validate the declaration on a clean checkout without gh.
fixture="$(mktemp -d)"
trap 'rm -rf "$fixture"' EXIT
mkdir "$fixture/scripts"
cp Agentfile.yaml TASKS.md "$fixture/"
cp scripts/check-task-backend.sh "$fixture/scripts/"
bash "$fixture/scripts/check-task-backend.sh"
printf '\n- [ ] Old queue entry\n' >> "$fixture/TASKS.md"
if bash "$fixture/scripts/check-task-backend.sh" 2>/dev/null; then
  fail "task backend check accepted a legacy queue"
fi
cp TASKS.md "$fixture/"
printf 'task_backend: tasks-md\n' > "$fixture/Agentfile.yaml"
if bash "$fixture/scripts/check-task-backend.sh" 2>/dev/null; then
  fail "task backend check accepted the old declaration"
fi
echo "ok task backend check accepts GitHub Issues and rejects the old queue"
