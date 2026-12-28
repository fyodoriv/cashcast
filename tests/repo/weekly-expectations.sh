#!/usr/bin/env bash
# The Sunday weekly does what the owner asked for on 2026-11-22: 7 results in
# order, MoneyWiz written without asking, nothing in Reminders or Calendar
# before the owner confirms, and the results page before any improvements.
set -euo pipefail
cd "$(dirname "$0")/../.."
fail() { echo "FAIL: $*" >&2; exit 1; }
has() { grep -qF -- "$2" <<< "$1" || fail "$3: missing: $2"; }

cmd="$(cat commands/cashcast-weekly.md)"
n=0
for want in "Real data from every bank today" "Write it, do not ask" \
  "The fewest transfers, with easy-to-type amounts" "Charges on the wrong card" \
  "Forecast and what to do next" "replace typing into MoneyWiz, except cash" "One results page"; do
  n=$((n + 1))
  line="$(grep -n -F -- "$want" <<< "$cmd" | head -1 | cut -d: -f1)"
  [ -n "$line" ] || fail "commands/cashcast-weekly.md: result $n missing: $want"
  [ "$(sed -n "${line}p" <<< "$cmd" | grep -oE '^[0-9]+\.')" = "$n." ] \
    || fail "commands/cashcast-weekly.md: \"$want\" is not result $n"
done
has "$cmd" "Put nothing
   into Reminders or Calendar until the owner confirms" "commands/cashcast-weekly.md"
has "$cmd" "bin/cashcast cards missed" "commands/cashcast-weekly.md"
has "$cmd" "Verify with the banks before you finish" "commands/cashcast-weekly.md"
has "$cmd" "Use only the live site balances read today" "commands/cashcast-weekly.md"
has "$cmd" "Every question and every hand step explains itself" "commands/cashcast-weekly.md"
has "$cmd" "Results first,
improvements second" "commands/cashcast-weekly.md"
has "$cmd" "Learn from
   forecast vs reality each time" "commands/cashcast-weekly.md"
has "$cmd" "Every gap is a bug to fix in this session" "commands/cashcast-weekly.md"
echo "ok /cashcast-weekly lists the owner's 7 results in order"

skill="$(awk '/^## Weekly session/{on=1; next} on && /^## /{exit} on' .claude/skills/cashcast/SKILL.md)"
has "$skill" '`commands/cashcast-weekly.md`' "skill Weekly session"
has "$(cat engine/src/core/commands.rs)" 'Arg::switch("--open-categories")' "local category handoff"
has "$skill" 'bin/cashcast web --open-categories' "local category handoff"
has "$skill" 'bin/cashcast moneywiz categorize --park-applied' "preserve completed edits before preview"
has "$skill" 'Check the merchant and bank description' "private merchant evidence"
has "$cmd" 'Use the matched merchant' "private merchant evidence"
for flow in "$cmd" "$skill"; do
  for want in 'Update the investment strategy every week under result 5' \
    'out/investment-strategy.html' 'out/investment-strategy.md' \
    'original 1-, 3- and 5-year dates' 'three sequential judge rounds' \
    'bin/cashcast invest-plan' 'reports/<user>/sunday.html'; do
    has "$flow" "$want" "weekly investment plan"
  done
done
echo "ok weekly result 5 keeps one strategy and the original milestones"
guide=skills/money-strategy/references/investment-plan.md
test -s "$guide" || fail "investment guide missing"
for flow in "$cmd" "$skill" "$(cat skills/invest-challenge/SKILL.md)" "$(cat skills/optimize-stocks/SKILL.md)"; do
  has "$flow" "$guide" "investment review route"
done
has "$(cat skills/money-strategy/SKILL.md)" "(references/investment-plan.md)" "direct plan route"
echo "ok direct, challenge, allocation and weekly routes use the same guide"
has "$skill" 'bin/cashcast fetch shape SERVICE' "skill Weekly session"
has "$skill" 'before asking for another sign-in' "skill Weekly session"
has "$skill" 'every bank, card and investment account' "skill Weekly session"
has "$skill" 'inactive_accounts' "skill Weekly session"
for flow in "$skill" "$cmd" "$(cat skills/fetch-exports/SKILL.md)"; do
  has "$flow" "fetch run td,cibc --headed" "Playwright first"
  has "$flow" "open-signins.ts --regular-chrome" "attended weekly"
  has "$flow" "one sign-in prompt" "attended weekly"
done
has "$skill" "ready tabs" "attended weekly"
has "$skill" "retry only that service" "attended weekly"
has "$skill" 'weekly --after-fetch' "skill Weekly session"
has "$skill" "Watch each step" "skill Weekly session"
has "$skill" "Successful transfer between" "skill Weekly session"
has "$skill" "two Open buttons" "skill Weekly session"
has "$skill" "verify the app exited" "skill Weekly session"
has "$skill" "Never dismiss an unknown alert" "skill Weekly session"
has "$skill" "verify a visible window" "skill Weekly session"
has "$skill" "headless" "skill Weekly session"
has "$(cat skills/fetch-exports/SKILL.md)" "retry only that service" "fetch-exports"
has "$skill" 'short bullet lists and emoji headings' "skill Weekly session"
has "$skill" "never pass it before the owner confirms" "skill Weekly session"
has "$skill" '"write away"' "skill Weekly session"
has "$skill" "Results page first" "skill Weekly session"
has "$skill" "cards missed" "skill Weekly session"
has "$skill" "Verify with the banks before you finish the sync" "skill Weekly session"
has "$skill" "Every question and every hand step explains itself" "skill Weekly session"
grep -qF -- "bin/cashcast sync all\` so the closed checks leave Reminders" <<< "$skill" \
  && fail "skill Weekly session still syncs Reminders before the owner confirms"
grep -qF -- "(Escape)" <<< "$skill" && fail "skill Weekly session closes MoneyWiz windows by keystrokes"
grep -qF -- "ask, then edit" <<< "$skill" && fail "skill Weekly session asks a question before the results page"
has "$skill" "After the page is sent: improvements" "skill Weekly session"
has "$skill" "Learn from forecast vs reality, every session" "skill Weekly session"
has "$skill" "Every gap is a bug to fix in this session" "skill Weekly session"
grep -qF -- "ask the owner whether
   to set" <<< "$skill" && fail "skill Weekly session asks before switching to a lower-miss forecast method"
echo "ok the skill's Weekly session follows the command and waits for the owner"

grep -qF '/cashcast-weekly' engine/src/tasks/weekly.rs \
  || fail "the weekly reminder does not point at /cashcast-weekly"
grep -qF 'fn weekly_sync_step' engine/src/core/cli.rs \
  || fail "weekly has no read-only task sync step"
echo "ok the Sunday reminder points at /cashcast-weekly and weekly reads the task sync only"

# The last Sunday of each month is the full-month session (owner, 2026-11-29).
month="$(cat commands/cashcast-monthly.md)"
has "$month" "last Sunday of each month" "commands/cashcast-monthly.md"
has "$month" 'follow `commands/cashcast-weekly.md`' "commands/cashcast-monthly.md"
has "$month" '"History gaps since …: none"' "commands/cashcast-monthly.md"
has "$month" '"Last day off: none" for every' "commands/cashcast-monthly.md"
has "$month" "equals its live site balance read today" "commands/cashcast-monthly.md"
has "$month" "two or more accounts stay off" "commands/cashcast-monthly.md"
has "$month" "Every gap is a bug to fix in this session" "commands/cashcast-monthly.md"
has "$month" "compare the month's forecast with what happened" "commands/cashcast-monthly.md"
has "$month" "Put nothing into Reminders or
Calendar until the owner confirms" "commands/cashcast-monthly.md"
grep -qF '/cashcast-monthly' engine/src/tasks/weekly.rs \
  || fail "the last-Sunday reminder does not point at /cashcast-monthly"
has "$skill" '`commands/cashcast-monthly.md`' "skill Weekly session"
grep -qF '/cashcast-monthly' commands/cashcast.md || fail "commands/cashcast.md does not route the month-end session"
echo "ok the last Sunday of the month points at /cashcast-monthly, the full-month sync"

for entry in "$cmd" "$skill"; do
  has "$entry" 'skills/bank-balances/SKILL.md' "weekly payment decisions"
  has "$entry" 'Today' "weekly first screen"
  has "$entry" 'Rest of this week' "weekly first screen"
  has "$entry" 'bin/cashcast tasks' "weekly task coverage"
done
bank="$(cat skills/bank-balances/SKILL.md)"
for phrase in 'remaining statement balance' 'scheduled payments' 'unknown' 'target date' 'running balance' 'uncovered' 'Rest of this week' 'next week' 'daily limit' 'bin/cashcast tasks'; do
  has "$bank" "$phrase" "weekly bank decisions"
done
if grep -Fq 'pay cards in full, keep' <<< "$cmd"; then fail "blanket payoff instruction"; fi
echo "ok weekly entry paths share the payment and calendar checks"
has "$bank" "existing authorized session" "missing statement fields after download"
for entry in "$cmd" "$skill"; do
  for phrase in "Visible without expanding" "forecast" "category repairs" "open decisions" "proof and technical details"; do
    has "$entry" "$phrase" "weekly visible decisions"
  done
done
for evidence in "moneywiz categorize --dry-run" "moneywiz edit --dry-run" "bin/cashcast spending" "bin/cashcast charges" "bin/cashcast cards bills"; do
  has "$skill" "$evidence" "weekly evidence"
done

for entry in "$cmd" "$skill"; do
  for phrase in 'Fix categories' '#/fixcategories' 'purchase description' 'proposed label' 'each category' 'workflow correction' 'per account' 'credit balance'; do
    has "$entry" "$phrase" "weekly owner feedback"
  done
  if grep -Eiq 'each category ask in chat|numbered chat review|Category review in chat|[Cc]ategory decisions ask in chat' <<< "$entry"; then
    fail "category review must use the existing Cashcast view"
  fi
  if grep -Eq 'Do every step without asking questions|does every step below without asking' <<< "$entry"; then
    fail "weekly instructions suppress category review"
  fi
done
has "$skill" "Leave unanswered" "weekly category hold"
has "$skill" "no separate HTML" "reuse the private category view"
has "$bank" "full available credit" "credit sign cross-check"
echo "ok weekly in-app review, workflow feedback and credit checks"
for entry in "$cmd" "$skill"; do
  has "$entry" 'identify the seller' 'merchant evidence before category questions'
  has "$entry" 'processor' 'distinguish intermediary from seller'
done
has "$skill" 'generic payment' 'no blind category prompts'
for entry in "$cmd" "$skill"; do
  has "$entry" 'multiple services' 'preserve separate subscription categories'
  has "$entry" 'purchase history' 'verify the service before asking'
done
for phrase in 'CASHCAST_MONEYWIZ_EDITS' 'reciprocal transfer' 'automatic suggestions' 'every reviewed row'; do
  has "$skill" "$phrase" 'verified category batch'
done

for route in commands/cashcast-weekly.md commands/cashcast-monthly.md .claude/skills/cashcast/SKILL.md; do
  has "$(cat "$route")" 'references/weekly-reports.md' "paired weekly publication"
done
for field in CASHCAST_PUBLISH_SUNDAY actions_as_of weekly_actions plan_b cashcast-actions cashcast-strategy; do
  has "$(cat skills/money-strategy/references/weekly-reports.md)" "$field" "weekly refresh"
done

for route in .claude/skills/cashcast/SKILL.md skills/money-strategy/references/{investment-plan,weekly-reports}.md; do
  has "$(cat "$route")" "five calendar days" "account and price freshness"
done

# Owner rules of 2026-12-20: the weekly checks MoneyWiz net worth flags and budgets.
skill="$(cat .claude/skills/cashcast/SKILL.md)"
has "$skill" "moneywiz budgets --check" "weekly budgets check"
has "$skill" "it must plan 0 flag changes" "weekly net worth flag check"

# Owner rules of 2026-12-20 for the weekly (command and skill both carry them).
cmd="$(cat commands/cashcast-weekly.md)"
skill="$(cat .claude/skills/cashcast/SKILL.md)"
for entry in "$cmd" "$skill"; do
  has "$entry" 'one Chrome tab group named "Cashcast"' "weekly tab group"
  has "$entry" "make the owner sign in" "weekly reuse tabs"
    has "$entry" "Claude in" "weekly CAPTCHA fallback"
  has "$entry" "[moneywiz.gift_accounts]" "weekly gift accounts"
  has "$entry" "What changed since last week" "weekly page in place"
  has "$entry" "Improvements made this week" "weekly page in place"
  has "$entry" "--unset NAME" "weekly duplicate balances"
  has "$entry" "bin/cashcast moneywiz history" "weekly earned and spent"
done
has "$cmd" "bin/cashcast api balances wise" "weekly Wise check"
has "$skill" "check Wise every week through its API" "weekly Wise check"
echo "ok the weekly keeps the owner rules of 2026-12-20"

has "$cmd" "bin/cashcast weekly --status" "weekly sync status"
has "$cmd" "#/weekly" "weekly report link"
has "$skill" "#/weekly" "weekly report link"
has "$skill" "bin/cashcast weekly --status" "weekly sync status"
echo "ok the weekly names its sync status and the Weekly view link"

has "$skill" 'The owner confirms once with **Back up and apply**' "one reviewed category write"
has "$skill" '**New category**' "create a category from the picker"
has "$skill" 'one-sided record' "outside investment handling"
payments="$(cat skills/money-strategy/references/weekly-reports.md)"
for term in 'Pay or transfer now' 'payment_decisions' 'scheduled_checked' 'funding_checked' 'review_on'; do
  has "$payments" "$term" "dated payment decisions"
done
echo "ok one confirmation and dated money decisions"
