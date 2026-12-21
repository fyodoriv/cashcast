#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."

fixture="$(mktemp -d)"
trap 'rm -rf "$fixture"' EXIT
export TMPDIR="$fixture"
export WRAP_UP_SKILL="$fixture/wrap-up"
export NEW_PROJECT_SKILL="$fixture/new-project"
mkdir -p "$fixture/scripts" "$fixture/private/logs" "$WRAP_UP_SKILL/scripts"
touch "$fixture/private/errors.jsonl" "$fixture/private/logs/errors.jsonl"
cp scripts/checkup.sh "$fixture/scripts/"
printf '#!/usr/bin/env bash\nexit "${OPEN_WORK_EXIT:-0}"\n' > "$WRAP_UP_SKILL/scripts/open-work.sh"
printf '#!/usr/bin/env bash\necho "<script>CHECKUP_CANARY</script>"\nexit "${DOCTOR_EXIT:-0}"\n' > "$fixture/scripts/doctor.sh"
printf '#!/usr/bin/env bash\nexit "${GATE_EXIT:-0}"\n' > "$fixture/scripts/check.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$fixture/scripts/metrics.sh"
chmod +x "$fixture/scripts/"*.sh

output="$(bash "$fixture/scripts/checkup.sh")"
report="$(printf '%s\n' "$output" | sed -n 's/^Report: //p')"
[ -f "$report" ]
[ "$report" != "${report#"$fixture"/}" ]
grep -q 'Healthy' "$report"
grep -q 'No blocking checks failed' "$report"

status=0
output="$(OPEN_WORK_EXIT=1 DOCTOR_EXIT=1 GATE_EXIT=1 bash "$fixture/scripts/checkup.sh")" || status=$?
[ "$status" -eq 1 ]
report="$(printf '%s\n' "$output" | sed -n 's/^Report: //p')"
grep -q 'Needs work' "$report"
grep -q 'Open work' "$report"
grep -q 'scripts/doctor.sh' "$report"
grep -q 'scripts/check.sh' "$report"
if grep -q CHECKUP_CANARY "$report"; then
  echo "FAIL: command output in checkup report" >&2
  exit 1
fi
[ "$(LC_ALL=C ls -ld "$report" | cut -c1-10)" = "-rw-------" ]
echo "ok checkup reports healthy and failed checks without copying terminal output"
