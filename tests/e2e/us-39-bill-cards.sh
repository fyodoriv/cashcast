#!/usr/bin/env bash
# US-39: move each recurring bill to the card that earns the most on it.
# `cards bills`: the bills, the card now, the best card, flags for billers
# with a card fee, and one-time reminder blocks that `reminders` picks up.
source "$(dirname "$0")/lib.sh"

PROFILE='
[[wallet.cards]]
id = "scotia-momentum-visa-infinite"
accounts = ["card-a"]
cap_reset = "10-26"

[[wallet.cards]]
id = "wealthsimple-visa-infinite-plus"
accounts = ["card-b"]
'

# monthly TEXT FIRST N AMOUNT: N charges 30 days apart, oldest first.
monthly() {
  local k
  for ((k = 0; k < $3; k++)); do
    echo "$(date -u -d "$2 + $((30 * k)) days" +%F 2> /dev/null || date -u -j -v+"$((30 * k))"d -f %F "$2" +%F),$1,-$4"
  done
}

person() {
  ok users add alex --province ON
  printf '%s' "$PROFILE" >> "$(home alex)/profile.toml"
  { echo "Date,Description,Amount"; monthly "NETFLIX.COM CANARY91" 2026-01-03 11 18.00; } > "$(home alex)/inbox/card-b.csv"
  { echo "Date,Description,Amount"; monthly "CHEXY RENT CANARY92" 2026-01-01 11 2000.00; } > "$(home alex)/inbox/card-a.csv"
  grant alex "$@"
}

us39_happy_lists_the_switch_and_its_reminder() {
  person agent:strategy
  ok cards bills --today 2026-11-30
  has "## Switch (1)" "| Netflix | monthly | 18.00 | streaming |" "Scotia" "netflix.com > Account > Manage payment method"
  has "## Do not switch (1)" "- Chexy (monthly 2,000.00, rent)"
  has "[[tasks]]" 'kind = "settings"'
  lacks "every =" "CANARY"
  # The confirmed block goes into profile.toml; the Reminders preview lists it.
  sed -n '/^```toml$/,/^```$/p' <<< "$OUT" | sed '1d;$d' >> "$(home alex)/profile.toml"
  ok reminders preview
  has "Move Netflix to Scotia"
  no_canary_on_disk alex
}

us39_error_withheld_without_consent() {
  person
  ok cards bills --today 2026-11-30
  has "Report saved for the owner only"; lacks "Netflix"
}

run_test us39_happy_lists_the_switch_and_its_reminder
run_test us39_error_withheld_without_consent
