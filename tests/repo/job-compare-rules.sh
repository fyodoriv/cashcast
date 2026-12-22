#!/usr/bin/env bash
# The job comparison is reachable from the start skill and the command, and its
# skill keeps the rules that protect private pay and the tax model.
# With a path, checks only that copy of the skill.
set -euo pipefail
cd "$(dirname "$0")/../.."
fail() { echo "FAIL: $*" >&2; exit 1; }

rules() {  # rules SKILL_FILE: every rule must be in the file
  local text rule
  text="$(tr -s ' \n' ' ' < "$1")"
  # shellcheck disable=SC2016 # the backticks are text to find, not commands
  for rule in \
    'Never run `careerbrew jobs market --show` yourself' \
    'Never copy a pay row into cashcast' \
    'never redo the tax by hand or in a new script' \
    'give the person the `consent grant` command it prints' \
    'Never assume a visa' \
    'follow careerbrew'"'"'s `careerbrew-job-market` skill' \
    'Run it at the planned budget and at the real spending' \
    'monthly average, from `bin/cashcast spending`' \
    'name the budget they use and give both results' \
    'their private `reports/` folder' \
    'Never name a winner' \
    'never from a search summary' \
    'Never put the person'"'"'s pay, rent, employer, plans or results in the repo' \
    'Never apply, message a recruiter or give notice for the person'; do
    grep -qF -- "$rule" <<< "$text" || { echo "$1: missing rule: $rule" >&2; return 1; }
  done
}

skill=skills/job-compare/SKILL.md
if [ "$#" -gt 0 ]; then rules "$1" || fail "job-compare rules"; echo "ok $1 has every rule"; exit 0; fi

rules "$skill" || fail "job-compare rules"
echo "ok the job-compare skill has every rule"

# A copy with only the header must fail, or this test checks nothing.
cut="$(mktemp)"; trap 'rm -f "$cut"' EXIT
awk '{print} /^---$/ && ++n == 2 {exit}' "$skill" > "$cut"
if rules "$cut" 2> /dev/null; then fail "a skill with no rules passed"; fi
echo "ok a copy without the rules fails"

for f in .claude/skills/cashcast/SKILL.md commands/cashcast.md; do
  grep -qF 'skills/job-compare' "$f" || fail "$f does not send job questions to skills/job-compare"
done
grep -q '^description:.*job offer' .claude/skills/cashcast/SKILL.md ||
  fail "the start skill's description does not name job questions"
echo "ok the start skill and /cashcast send job questions to the skill"
