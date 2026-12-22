#!/usr/bin/env bash
# US-43: compare a job in two cities: what I would save a year after tax and
# living costs. `jobs compare`, with a stub in place of careerbrew. Synthetic
# person and amounts.
source "$(dirname "$0")/lib.sh"

person() {
  ok users add alex --province ON
  cat > "$(home alex)/profile.toml" <<'TOML'
province = "ON"
[income]
employment = 200000
[job]
city = "toronto"
role = "web"
level = "senior"
cash_after_tax = 130000
retirement = 20000
[rent]
monthly = 3000
[goals]
monthly_spending = 9000
TOML
  export CASHCAST_CAREERBREW="$T/careerbrew"
  printf '#!/bin/sh\ncat "%s"\n' "$FIXTURES/careerbrew-jobs-market.json" > "$CASHCAST_CAREERBREW"
  chmod +x "$CASHCAST_CAREERBREW"
}

us43_happy_compares_my_job_with_the_other_city() {
  person
  grant alex agent:strategy
  ok jobs compare --role web --fx 1.4394 --rent-away 6040
  has "**web senior:**" "your job" "(your row)" "Break-even pay" "## Can you work there?" "not legal advice" "## Sources"
  ok jobs compare --role web --home market
  lacks "your job"
  export CASHCAST_CAREERBREW="$T/missing"
  ok jobs compare --pay 250000 --city san-francisco --fx 1.4394
  has "**offer:**" "your job" "Break-even pay"
  event_any alex '.event == "report_shown" and .command == "jobs"'
}

us43_error_withheld_without_consent_and_says_what_is_missing() {
  person
  ok jobs compare --role web
  has "Report saved for the owner only"
  lacks "Break-even" "CA$" "CANARY"
  event_any alex '.event == "report_withheld" and .command == "jobs"'
  try jobs compare --role astronaut
  code_is 2
  has "astronaut" "web"
  lacks "CANARY"
  export CASHCAST_CAREERBREW="$T/missing"
  try jobs compare
  code_is 2
  has "github.com/fyodoriv/careerbrew" "--pay N --city C"
  : > "$(home alex)/profile.toml"
  try jobs compare --pay 250000 --city toronto
  code_is 2
  has "--rent" "rent.monthly"
  try jobs compare --pay 250000 --city toronto --rent 3000
  code_is 2
  has "--spending" "goals.monthly_spending"
}

run_test us43_happy_compares_my_job_with_the_other_city
run_test us43_error_withheld_without_consent_and_says_what_is_missing
