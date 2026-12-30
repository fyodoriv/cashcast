#!/usr/bin/env bash
# The Sunday weekly does what the owner asked for on 2026-11-22: 7 results in
# order, MoneyWiz written without asking, nothing in Reminders or Calendar
# before the owner confirms, and the Cashcast UI before any improvements.
set -euo pipefail
cd "$(dirname "$0")/../.."
fail() { echo "FAIL: $*" >&2; exit 1; }
has() { grep -qF -- "$2" <<< "$1" || fail "$3: missing: $2"; }

cmd="$(cat commands/cashcast-weekly.md)"
[ "${#cmd}" -le 8000 ] || fail "weekly command exceeds AgentBrew's 8000 character limit"
month="$(cat commands/cashcast-monthly.md)"
guide_ui="$(cat skills/money-strategy/references/weekly-reports.md)"
guided="$(cat .claude/skills/cashcast/SKILL.md)"
# One owner request starts the whole session, even when a specialized skill
# or the month-end reminder is the first route the agent sees.
legacy_instruction() {
  local normalized
  normalized="$(tr -s '[:space:]' ' ' <<< "$1")"
  grep -Eiq 'without asking questions|from step 0 without asking|CASHCAST_PUBLISH_SUNDAY|cashcast-review YYYY|sunday\.html|self-contained HTML|publish both pages|paired publication|ask which next actions' <<< "$normalized"
}
for stale in 'Do every step without asking questions.' $'Ask which\n next actions to take.' 'Write a self-contained HTML report.'; do
  legacy_instruction "$stale" || fail "missed a stale session instruction"
done
for route in commands/cashcast{,-weekly,-monthly}.md .claude/skills/cashcast/SKILL.md \
  skills/{monthly-review,start-session}/SKILL.md skills/money-strategy/references/{weekly-reports,investment-plan}.md; do
  content="$(cat "$route")"
  if legacy_instruction "$content"; then
    fail "$route suppresses questions, hands off early or requests a separate report"
  fi
done
for entry in "$cmd" "$month" "$guided"; do
  for phrase in 'CASHCAST_GUIDED_UI=1' 'interactive' 'in parallel' 'forecast' 'investment strategy' 'Cashcast UI'; do
    has "$entry" "$phrase" "full guided session"
  done
done
for flow in "$cmd" "$month" "$guided"; do
  rule="$(tr -s '[:space:]' ' ' <<< "$flow")"
  for phrase in 'owner sets a 95% minimum' 'automatically resolve' 'approved scope' \
    'at least 95%' 'verify before and after' 'remaining questions in Cashcast'; do
    has "$rule" "$phrase" "owner-selected confidence threshold"
  done
done
rule="$(tr -s '[:space:]' ' ' <<< "$guided")"
for phrase in '94.9% stays open' '95% qualifies' 'Never invent a score' \
  '“Sure” has no numeric value' 'Conflicting evidence' 'never authorizes a write' \
  'never pay, transfer or trade'; do
  has "$rule" "$phrase" "confidence boundary and approvals"
done
echo "ok both guided reviews use the owner's exact confidence threshold within existing approvals"
for entry in "$(cat commands/cashcast.md)" "$(cat skills/start-session/SKILL.md)" "$guided"; do
  has "$entry" 'weekly session' "weekly routing"
  has "$entry" 'monthly session' "monthly routing"
done
has "$(cat skills/monthly-review/SKILL.md)" 'commands/cashcast-monthly.md' 'full month route'
has "$month" 'bin/cashcast review' "monthly checklist"
has "$month" '#/review' "monthly checklist in Cashcast"
for flow in "$month" "$guided" "$(cat skills/monthly-review/SKILL.md)"; do
  has "$flow" 'Resolve monthly checks automatically' 'automatic monthly review'
  has "$flow" 'No manual checkmarks' 'no manual completion'
done
has "$guided" 'Keep separate transaction IDs' 'same-day purchases'
for flow in "$cmd" "$month" "$guided" "$guide_ui" "$(cat skills/apple-sync/SKILL.md)"; do
  has "$flow" 'bin/cashcast reminders sync' 'approved Reminders write'
  has "$flow" 'bin/cashcast calendar sync' 'approved Calendar write'
  has "$flow" 'Apple approval excludes Notion' 'scope of Apple writes'
done
if grep -E 'not responding.*sync all|removals held.*sync all' engine/src/tasks/{apple,sync}.rs; then
  fail 'an Apple recovery message suggests syncing unrelated destinations'
fi
for flow in "$guided" "$guide_ui"; do
  for target in '#/forecast?section=plan' '#/forecast?section=strategy' 'Holdings under Records'; do
    has "$flow" "$target" "combined forecast navigation"
  done
done
for phrase in 'agent:strategy' 'timeline' 'loading state' 'payment checks'; do
  has "$guided" "$phrase" "guided checks and progress"
done
for flow in "$cmd" "$month" "$guided" "$guide_ui" "$(cat skills/bank-balances/SKILL.md)" "$(cat skills/monthly-review/SKILL.md)"; do
  rule="$(tr -s '[:space:]' ' ' <<< "$flow")"
  for phrase in 'current provider' 'Never ask the owner to look up or enter' 'keep the hold'; do
    has "$rule" "$phrase" "automatic bank checks"
  done
  if grep -Eiq 'weekly --answers|one factual question|ask the person to type|ask for a phone match|one missing fact at a time|ask (for|about) (a |the )?sync preference' <<< "$rule"; then
    fail "guided sessions must not delegate bank checks or ask for a preview preference"
  fi
done
for flow in "$cmd" "$month" "$guided" "$guide_ui" "$(cat skills/monthly-review/SKILL.md)"; do
  rule="$(tr -s '[:space:]' ' ' <<< "$flow")"
  for phrase in 'bin/cashcast reminders preview' 'bin/cashcast calendar preview' 'without asking' 'explicit approval'; do
    has "$rule" "$phrase" "automatic local preview and owner-approved Apple writes"
  done
done
for phrase in 'dated evidence' 'rent charge' 'scheduled payment' 'cleared cash' 'separate approval'; do
  has "$(tr -s '[:space:]' ' ' <<< "$guide_ui")" "$phrase" "specific payment evidence"
done
echo "ok weekly and monthly sessions check bank facts and preview Apple changes automatically"
for entry in "$guided" "$guide_ui"; do
  review="$(tr -s '[:space:]' ' ' <<< "$entry")"
  for phrase in 'one loading state' 'active timeline row' 'unclickable until complete' 'header or footer' 'signed-in Cashcast tab'; do
    has "$review" "$phrase" "weekly and monthly progress"
  done
  if grep -Fq 'Give every unfinished block a loading state' <<< "$review"; then
    fail "only the active timeline row shows loading"
  fi
done
order="$(awk '
  /web --open-weekly-orca/ { opens++; opened=NR }
  /CASHCAST_GUIDED_UI=1 bin\/cashcast fetch run td,cibc --headed/ { batch=NR }
  /After all API and bank checks/ { checked=NR }
  /CASHCAST_GUIDED_UI=1 bin\/cashcast weekly --after-fetch/ { weekly=NR }
  END { print (opens == 1 && opened < batch && batch < checked && checked < weekly) }
' <<< "$guided")"
[ "$order" = 1 ] || fail "open once before the batch and run weekly only after API and bank checks"
for phrase in 'every unresolved' 'after each answer' 'Never tell the owner to wait' 'one writer' 'verify the result' 'weekly --after-fetch' 'Questions to ask' 'bin/cashcast forecast'; do
  has "$guided" "$phrase" "interactive resolution"
done
for phrase in 'web --open-weekly-orca' '#/weekly' '#/forecast' '#/forecast?section=strategy' 'Never create' 'custom HTML' 'source' 'destination' 'amount' 'deadline'; do
  has "$guide_ui" "$phrase" "Cashcast handoff"
done
echo "ok both guided sessions resolve questions and show dated actions in Cashcast"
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
  for target in '#/categories' 'Ask one question at a time' 'Preview is not a write' 'Never ask for a file or a manual rename'; do
    has "$flow" "$target" "guided category cleanup"
  done
  for want in 'Update the investment strategy every week under result 5' \
    '#/forecast?section=strategy' '#/forecast' \
    'original 1-, 3- and 5-year dates' 'three sequential judge rounds' \
    'bin/cashcast invest-plan' '#/weekly'; do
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
has "$skill" "After the Cashcast review" "skill Weekly session"
has "$skill" "Learn from forecast vs reality, every session" "skill Weekly session"
has "$skill" "Every gap is a bug to fix in this session" "skill Weekly session"
grep -qF -- "ask the owner whether
   to set" <<< "$skill" && fail "skill Weekly session asks before switching to a lower-miss forecast method"
echo "ok the Weekly session asks for approval before external writes"

grep -qF '/cashcast-weekly' engine/src/tasks/weekly.rs \
  || fail "the weekly reminder does not point at /cashcast-weekly"
grep -qF 'fn weekly_sync_step' engine/src/core/cli.rs \
  || fail "weekly has no read-only task sync step"
echo "ok the Sunday reminder points at /cashcast-weekly and weekly reads the task sync only"

# The last Sunday of each month is the full-month session (owner, 2026-11-29).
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
  has "$(cat "$route")" 'references/weekly-reports.md' "weekly UI verification"
done
for field in CASHCAST_GUIDED_UI actions_as_of weekly_actions plan_b weekly_notes weekly_hold; do
  has "$guide_ui" "$field" "weekly refresh"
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

for entry in "$cmd" "$month" "$(cat commands/cashcast-tasks.md)"; do
  has "$entry" 'skills/money-strategy/references/weekly-reports.md' "shared rent check"
done
for rule in 'rent-ready-YYYY-MM-DD' 'bin/cashcast tasks list --json' \
  'tasks verdict "$id" pass' 'full posted charge' 'pending authorization' \
  'landlord receipt' 'next occurrence' 'before Apple previews'; do
  has "$payments" "$rule" "automatic rent readiness"
done
echo "ok rent readiness uses the dated occurrence and separates receipt"

for guide in "$cmd" "$skill" "$payments"; do
  has "$guide" "statement_remaining_cents" "statement evidence"
  has "$guide" "optional target" "utilization is separate"
  has "$guide" "separate transfers" "no inferred account group match"
done
for guide in "$cmd" "$month" "$skill" "$payments"; do
  has "$guide" "scheduled_cents" "show per-card shortfalls without duplicate payments"
done
for guide in "$cmd" "$skill"; do
  has "$guide" "matched bank description" "separate issuer evidence from a MoneyWiz label"
  has "$guide" "A MoneyWiz link cannot prove the recipient" "do not infer where a transfer went"
done
for guide in "$cmd" "$month" "$skill"; do
  has "$guide" "Recheck every open transfer" "verify all gaps before asking the owner"
  has "$guide" "moneywiz edit --card-payments-only --copy-only" "test verified payment repairs on a copy"
done
