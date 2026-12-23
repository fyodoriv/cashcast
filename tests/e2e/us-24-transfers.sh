#!/usr/bin/env bash
# US-24: from the balances an agent read on the bank sites, plan the e-Transfers
# that bring each bank to its keep amount. The browser part runs in the agent
# (skills/bank-balances); here the CLI it relies on: `transfers`.
source "$(dirname "$0")/lib.sh"

PROFILE='
[transfers]
hub = "hub-chequing"
daily_limit = 3000

[[banking.accounts]]
id = "hub-chequing"
keep = 15000

[[banking.accounts]]
id = "alpha-chequing"
keep = 6500

[[wallet.cards]]
id = "alpha-visa"
target = 250
'

person() {
  ok users add alex --province ON
  printf '%s' "$PROFILE" >> "$(home alex)/profile.toml"
  grant alex "$@"
}

us24_happy_plans_quick_amounts_under_the_daily_limit() {
  person agent:strategy
  ok transfers --balance hub-chequing=40000 --balance alpha-chequing=1000 --balance alpha-visa=1530.25
  has 'Each account sends at most $3,000 a day' 'Hub chequing → Alpha chequing: **$3,000**'
  has 'Pay the full current balance of Alpha visa from Alpha chequing: $1,530.25' "## Day 2" "| Alpha chequing |"
}

us24_error_unknown_account_and_withheld_without_consent() {
  person agent:strategy
  try transfers --balance nope=1; has "nope is not an account"
  grant alex
  ok transfers --balance alpha-chequing=1000
  has "Report saved for the owner only"; lacks 'Alpha chequing'
}

us24_savings_fund_a_short_bank_and_take_idle_cash() {
  person agent:strategy
  printf '%s' '
[[banking.accounts]]
id = "alpha-savings"
kind = "savings"
link = "alpha-chequing"
rate = 0.03
transfer_days = 0
use = "sweep"
' >> "$(home alex)/profile.toml"
  ok transfers --balance hub-chequing=15000 --balance alpha-chequing=3000 --balance alpha-savings=9000
  has 'Alpha savings → Alpha chequing' 'from its own savings: same bank, instant, free'
  lacks 'Hub chequing → Alpha chequing'
  ok transfers --balance hub-chequing=15000 --balance alpha-chequing=16500 --balance alpha-savings=100
  has 'Alpha chequing → Alpha savings' 'a year' '## Interest gained'
}

run_test us24_happy_plans_quick_amounts_under_the_daily_limit
run_test us24_error_unknown_account_and_withheld_without_consent
run_test us24_savings_fund_a_short_bank_and_take_idle_cash
