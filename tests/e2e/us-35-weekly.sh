#!/usr/bin/env bash
# US-35: the Sunday session in one command. `weekly` runs every check and the
# forecast, then lists overlaps (two tasks asking for the same work) and this
# week's moves, and saves out/weekly.html.
source "$(dirname "$0")/lib.sh"

PROFILE='
[[tasks]]
id = "pay-canary-a"
title = "Pay Canary card down to $400 (closes 25th)"
kind = "money"
due = 2026-11-23

[[tasks]]
id = "pay-canary-b-2026-11"
title = "Pay Canary Momentum Visa down to $400.00"
kind = "money"
due = 2026-11-23

[[tasks]]
id = "refresh-data"
title = "Refresh cashcast data and check the forecast"
kind = "read"
due = 2026-11-27

[[tasks]]
id = "call-bank"
title = "Call the bank about the fee"
kind = "settings"
due = 2026-11-14

[weekly]
notes = "Safe amount: chequing minus the floor."
'

person() {
  ok users add alex --province ON
  printf '%s' "$PROFILE" >> "$(home alex)/profile.toml"
  grant alex "$@"
}

us35_happy_one_run_checks_overlaps_and_moves() {
  person agent:aggregates agent:strategy
  ok config set weekly.standalone_file true  # the old standalone file is off by default
  ok weekly --dry-run --today 2026-11-17
  # Every step ran, each under its own heading, in order.
  has "# Weekly cashcast session, Tue Nov 17, 2026"
  has '## Forecast · `bin/cashcast forecast`'
  has "Skipped: transfers need today's balances"
  ok weekly --dry-run --today 2026-11-17 --balance nope=1
  has '## Transfers between your banks · `bin/cashcast transfers --balance nope=1`'
  # `cards now` gets card ids only: a bank balance must not stop that step.
  has '## Which card to use now · `bin/cashcast cards now`'
  # Charges on a card that earns less, totals only.
  has '## Charges on a card that earns less (last 7 days) · `bin/cashcast cards missed`'
  lacks '`bin/cashcast cards now --balance nope=1`'
  lacks 'is not a card in [[wallet.cards]]'
  ok weekly --dry-run --today 2026-11-17
  has '## What to invest where'
  # optimize runs only once the forecast clears the cash floor, like invest-plan.
  lacks '## Where new money goes · `bin/cashcast optimize`'
  has '## Tasks cashcast closes itself · `bin/cashcast tasks`'
  has '## Reminders, Calendar and Notion · `bin/cashcast sync status`'
  # A week is done only when the data is current: the run names what is not.
  has '## Not up to date ('
  # The Sunday downloads need bank site access: the run says so before it lapses.
  has '## Bank site access'
  has 'Bank site access not granted: the Sunday downloads need it. Run in Terminal: bin/cashcast consent grant agent:browser-read'
  # The two pay-downs of one card are one overlap; the refresh is the weekly's own work.
  has "## Overlaps (2)"
  has '`pay-canary-a` repeats `pay-canary-b-2026-11`: the same card paid down to the same target on the same day'
  has '`refresh-data` repeats `bin/cashcast weekly`'
  has "## Money moves you make (1)"
  has '- Mon Nov 23: Pay Canary Momentum Visa down to $400.00 (`pay-canary-b-2026-11`)'
  has '- Sat Nov 14 (overdue): Call the bank about the fee (`call-bank`)'
  lacks '(`pay-canary-a`)'
  has "## Your weekly notes" "Safe amount: chequing minus the floor."
  has "Saved: " "weekly.html (2 overlap(s)"
  [ -s "$(home alex)/out/weekly.html" ] || fail "no weekly.html"
  [ "$(stat -c %a "$(home alex)/out/weekly.md" 2>/dev/null || stat -f %Lp "$(home alex)/out/weekly.md")" = 600 ] \
    || fail "weekly.md is not mode 600"
  event_any alex '.event == "weekly" and .overlaps == 2'
  no_canary_on_disk alex
}

us35_error_moves_withheld_without_consent() {
  person agent:aggregates
  ok weekly --dry-run --today 2026-11-17
  # The steps still ran; the moves name amounts, so they stay with the owner.
  has '## Forecast · `bin/cashcast forecast`'
  has "Report saved for the owner only"
  lacks "## Money moves you make"
}

us35_owner_terminal_sees_every_step() {
  # The owner runs it in a real terminal (a pty), with no agent grants: the
  # captured steps are still theirs, and the one-run token file is gone after.
  command -v script > /dev/null || skip "no script(1)"
  person
  local cmd=("$CLI" --user alex weekly --dry-run --today 2026-11-17)
  local clean=(env -u CASHCAST_AGENT -u CLAUDECODE -u CLAUDE_CODE_ENTRYPOINT -u CODEX_SANDBOX
    -u CODEX_MANAGED_BY_NPM -u CURSOR_AGENT -u CURSOR_TRACE_ID -u AIDER_MODEL -u GEMINI_CLI)
  if script --version > /dev/null 2>&1; then
    OUT="$("${clean[@]}" script -qec "${cmd[*]}" /dev/null < /dev/null)"  # util-linux
  else
    OUT="$("${clean[@]}" script -q /dev/null "${cmd[@]}" < /dev/null)"  # BSD
  fi
  canary_check weekly
  lacks "Report saved for the owner only"
  has "## Money moves you make (1)"
  [ ! -e "$PRIVATE/out/owner-run.token" ] || fail "the owner-run token file was left behind"
}

us35_after_fetch_skips_only_the_scripted_downloads() {
  person agent:aggregates agent:strategy
  ok config set fetch.scripts td
  export HOME="$T"
  ok weekly --after-fetch --today 2026-11-17
  lacks 'bin/cashcast fetch run'
  has 'bin/cashcast fetch plan' 'bin/cashcast forecast' 'bin/cashcast sync status'
  has 'Site downloads were handled separately'
  has "weekly: starting forecast" "weekly: starting sync" "weekly: finished sync (exit "
}

run_test us35_after_fetch_skips_only_the_scripted_downloads
run_test us35_happy_one_run_checks_overlaps_and_moves
run_test us35_error_moves_withheld_without_consent
run_test us35_owner_terminal_sees_every_step

publish_sunday() {
  local day="$1"
  CASHCAST_PUBLISH_SUNDAY=1 "$CLI" invest-plan --today "$day" <<HTML
<!doctype html><html lang="en"><meta name="viewport" content="width=device-width">
<!--cashcast-review $day--><h1>This week</h1><!--cashcast-actions-->
<section id="invest"><h2>Investments</h2><!--cashcast-strategy--></section></html>
HTML
}
us35_investment_review_refreshes_without_a_clear_forecast() {
  person agent:aggregates agent:strategy
  ok config set weekly.standalone_file true  # the old standalone file is off by default
  export HOME="$T"
  local h
  h="$(home alex)"
  mkdir -p "$h/inbox"
  cp "$FIXTURES/ledger-wealthsimple-activity.csv" "$h/inbox/activity.csv"
  cat >> "$h/profile.toml" <<'PROFILE'
[investment_strategy]
enabled = true
year = 2026
rrsp_target = 750
providers = ["wealthsimple"]
goals = "Protect near-term savings"
roadmap_start = "2026-11-17"
actions_as_of = "2026-11-17"
weekly_actions = [
  { when = "Today", action = "Protect the first payment", why = "Income arrives later.", plan_b = "If it clears, keep the balance available." },
  { when = "After payday", action = "Restore the reserve", why = "The next bill could use it.", plan_b = "If pay is late, defer the deposit." },
  { when = "Next week", action = "Keep investments on hold", why = "Costs are missing.", plan_b = "If resolved, recalculate." }
]
PROFILE
  ok weekly --after-fetch --today 2026-11-17
  has "investment-strategy.html" "Hold the extra" "Why I would wait"
  local sunday="$HOME/.local/state/cashcast/reports/alex/sunday.html"
  publish_sunday 2026-11-17 > "$T/first"
  for file in "$sunday" "$h/out/weekly.html" "$h/out/investment-strategy.html"; do
    grep -q 'prefers-color-scheme: dark' "$file" || fail "missing report palette"
    grep -q 'class="priorities"' "$file" || fail "missing proposed actions"
    grep -q 'Protect the first payment' "$file" || fail "missing first action"
    grep -q "Refresh before investing" "$file" || fail "missing five-day hold"
  done
  if publish_sunday 2026-11-24 > "$T/rejected" 2>&1; then fail "accepted stale priorities"; fi
  grep -q 'Protect the first payment' "$sunday" || fail "lost the previous Sunday page"
  has "1. Liquidity" "2. Portfolio risk" "3. Tax and timing"
  grep -q 'href="investment-strategy.html"' "$h/out/weekly.html" || fail "weekly report link"
  grep -q 'href="investment-strategy.md"' "$h/out/weekly.html" || fail "weekly Markdown link"
  grep -q 'Hold the extra' "$h/out/investment-strategy.md" || fail "blocked review"
  grep -q 'Protect near-term savings' "$h/out/investment-strategy.html" || fail "missing policy"
  test -s "$h/data/investment-history/2026-11-17.json" || fail "missing baseline"
  ok weekly --dry-run --today 2026-11-18
  has 'investment-strategy-preview.html'
  grep -q 'href="investment-strategy-preview.md"' "$h/out/weekly.html" || fail "preview Markdown link"
  test ! -e "$h/data/investment-history/2026-11-18.json" || fail "dry run changed history"
  grep -q '2026-11-17 · All amounts' "$h/out/investment-strategy.html" || fail "preview replaced plan"
  sed 's/actions_as_of = "2026-11-17"/actions_as_of = "2026-11-24"/;s/Protect the first payment/Keep the cleared funds available/' "$h/profile.toml" > "$T/updated"
  mv "$T/updated" "$h/profile.toml"
  ok weekly --after-fetch --today 2026-11-24
  publish_sunday 2026-11-24 > "$T/second"
  for file in "$sunday" "$h/out/weekly.html" "$h/out/investment-strategy.html" "$h/out/investment-strategy.md"; do
    grep -q 'Keep the cleared funds available' "$file" || fail "missing second action"
    if grep -q 'Protect the first payment' "$file"; then fail "stale action"; fi
    grep -q "Refresh before investing" "$file" || fail "missing five-day hold"
  done
  grep -q 'investment-strategy.html' "$sunday" || fail "Sunday link missing"
  grep -q 'investment-strategy.md' "$sunday" || fail "Sunday Markdown missing"
  grep -q 'href="investment-strategy.html"' "$h/out/weekly.html" || fail "weekly link changed"
  for format in md html; do
    local plan="$h/out/investment-strategy.$format"
    grep -q '2026-11-24 · All amounts' "$plan" || fail "stale $format"
    grep -q 'November 2031' "$plan" || fail "lost long-term milestone"
  done
  grep -q 'Compared with 2026-11-17' "$h/out/investment-strategy.md" || fail "missing changes"
  ok invest-plan --today 2026-11-24
  has "Investment strategy" "Realized results" "investment-strategy.html"
  test ! -e "$h/out/investment-history" || fail "dated report copies"
  grep -q 'Compared with 2026-11-17' "$h/out/investment-strategy.html" || fail "retry lost baseline"
  no_canary_on_disk alex
}
us35_investment_requires_both_scopes() {
  person agent:strategy
  export HOME="$T"
  printf '\n[investment_strategy]\nenabled = true\ngoals = "Private investment policy"\n' >> "$(home alex)/profile.toml"
  ok weekly --after-fetch --today 2026-11-17
  has "investment-strategy.html"
  lacks "Private investment policy" "Hold the extra"
}
run_test us35_investment_review_refreshes_without_a_clear_forecast
run_test us35_investment_requires_both_scopes

us35_guided_review_stays_in_cashcast() {
  person agent:aggregates agent:strategy
  ok config set weekly.standalone_file true
  CASHCAST_GUIDED_UI=1 ok weekly --dry-run --today 2026-11-17 --after-fetch
  has "Open the Weekly report in Cashcast."
  [ -s "$(home alex)/out/weekly.md" ] || fail "missing review"
  [ ! -e "$(home alex)/out/weekly.html" ] || fail "unexpected standalone report"
}
run_test us35_guided_review_stays_in_cashcast

us35_guided_fetch_waits_for_a_fresh_report() {
  person actions:site-fetch agent:aggregates agent:strategy
  local state generation
  state="$(home alex)/data/session.json"
  ok config set fetch.scripts none
  CASHCAST_GUIDED_UI=1 CASHCAST_WEEKLY_CHILD=1 ok fetch run
  [ ! -e "$state" ] || fail "child replaced the parent run"
  CASHCAST_GUIDED_UI=1 ok fetch run
  jq -e '(.running == false) and (.failed | index("Report refresh pending"))' "$state" >/dev/null || fail "old report still usable"
  generation="$(jq -er '.generation | select(length > 0)' "$state")" || fail "no run identifier"
  export HOME="$T"
  CASHCAST_GUIDED_UI=1 ok weekly --after-fetch
  jq -e --arg prev "$generation" '(.running == false) and (.generation != $prev)
    and (.failed | index("Report refresh pending") == null)
    and (.done | index("Investment strategy") == null)
    and (.done | index("Investment holdings") == null)' "$state" >/dev/null || fail "incorrect report progress"
}
run_test us35_guided_fetch_waits_for_a_fresh_report
