#!/usr/bin/env bash
# US-23: a readiness verdict belongs to one rent cycle.
source "$(dirname "$0")/lib.sh"

us23_rent_readiness_preserves_the_receipt_and_next_cycle() {
  setup_person
  cat >> "$(home alex)/profile.toml" <<'EOF'
[[tasks]]
id = "rent-ready"
title = "Check rent funding"
kind = "read"
due = 2026-10-25
every = "month"

[[tasks]]
id = "rent-receipt"
title = "Check the landlord ledger"
kind = "read"
due = 2026-11-01
every = "month"
EOF
  local id=rent-ready-2026-10-25 day=2026-10-28
  ok tasks verdict "$id" fail --reason "Pending only" --today "$day"
  ok tasks list --json --today "$day"
  jq -e --arg id "$id" 'any(.[]; .id == $id and .lane == "agent")' <<< "$OUT" >/dev/null ||
    fail "pending activity closed readiness"
  ok tasks verdict "$id" pass --reason "Rent readiness verified for this cycle" --today "$day"
  try tasks verdict "$id" pass --reason "Repeat review" --today "$day"
  code_is 1
  try tasks verdict rent-ready-2026-11-25 pass --reason "Wrong cycle" --today "$day"
  code_is 1
  has "not before"
  ok tasks list --json --today "$day"
  jq -e --arg id "$id" 'all(.[]; .id != $id) and
    any(.[]; .id == "rent-ready-2026-11-25") and
    any(.[]; .id == "rent-receipt-2026-11-01")' <<< "$OUT" >/dev/null ||
    fail "readiness did not advance exactly one cycle or closed the receipt"
}

run_test us23_rent_readiness_preserves_the_receipt_and_next_cycle
