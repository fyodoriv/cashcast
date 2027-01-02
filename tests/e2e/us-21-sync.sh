#!/usr/bin/env bash
# US-21: Reminders, Calendar and Notion tasks stay in step (`sync all`, `sync status`).
# The two-way behaviour runs against fake apps in the engine tests; here the
# CLI paths that need no macOS app.

# Never call the host scheduler or task destinations, even on macOS.
source "$(dirname "$0")/lib.sh"

person() {
  export HOME="$T/home"
  export PATH="$T/bin:$PATH"
  mkdir -p "$HOME/Library/LaunchAgents" "$T/bin"
  cat > "$T/bin/launchctl" <<'FAKE'
#!/bin/sh
case "$1:$2" in
  print-disabled:gui/*)
    [ "$#" -eq 2 ] || exit 99
    [ "${JOB_STATE:-absent}" != unknown ] || exit 1
    printf 'disabled services = {\n'
    printf '  "ca.cashcast.sync.alex-other" => disabled\n  "ca.cashcast.sync.default" => disabled\n'
    case "${JOB_STATE:-absent}" in
      disabled) printf '  "ca.cashcast.sync.alex" => disabled\n' ;;
      loaded|running) printf '  "ca.cashcast.sync.alex" => enabled\n' ;;
    esac
    printf '}\n'
    ;;
  print:gui/*/ca.cashcast.sync.alex)
    [ "$#" -eq 2 ] || exit 99
    case "${JOB_STATE:-absent}" in
      loaded) printf '%s = {\n  state = not running\n}\n' "$2" ;;
      running) printf '%s = {\n  state = running\n}\n' "$2" ;;
      unknown) exit 1 ;;
      *) printf 'Could not find service "ca.cashcast.sync.alex" in domain\n' >&2; exit 113 ;;
    esac
    ;;
  print:gui/*/ca.cashcast.sync.default)
    [ "$#" -eq 2 ] || exit 99
    printf 'Could not find service "ca.cashcast.sync.default" in domain\n' >&2; exit 113
    ;;
  *) touch "$T_UNEXPECTED"; exit 99 ;;
esac
FAKE
  for program in curl osascript; do
    printf '#!/bin/sh\ntouch "$T_UNEXPECTED"\nexit 99\n' > "$T/bin/$program"
  done
  chmod +x "$T/bin/"*
  export T_UNEXPECTED="$T/unexpected-call"
  ok users add alex --province ON
  grant alex agent:strategy agent:aggregates
}

us21_happy_status_lists_each_target_and_how_to_turn_it_on() {
  person
  try sync status --today 2026-10-25; code_is 1; has "out of step"
  has "consent grant local:reminders" "tasks_database" "ca.cashcast.sync.default (retired)"
  # Seed the offline marker. If sync calls the daily refresh, it prints the
  # marker's message without reaching the network.
  unset CASHCAST_LIVE
  mkdir -p "$PRIVATE/live"
  touch "$PRIVATE/live/failed-2026-10-25"
  ok sync all --today 2026-10-25; has "Nothing to sync yet"; lacks "Live rates:"
  [ ! -e "$T_UNEXPECTED" ] || fail "sync attempted an unexpected command"
}

us21_error_notion_without_its_consent_says_so() {
  person
  printf '[notion]\ntasks_database = "db-canary"\n' > "$(home alex)/cashcast.toml"
  try sync status --today 2026-10-25; has "consent grant cloud:notion"
  try sync sheets; has "usage: bin/cashcast sync sheets SHEET_ID"
}

us21_status_reports_independent_scheduler_states_without_writes() {
  person
  local agents="$HOME/Library/LaunchAgents" definition
  definition="$agents/ca.cashcast.sync.alex.plist"
  printf 'retired job fixture\n' > "$agents/ca.cashcast.sync.default.plist"
  cp -R "$agents" "$T/agents-before"
  cp -R "$PRIVATE" "$T/private-before"

  try sync status; code_is 1
  has "ca.cashcast.sync.alex: definition: absent, disabled: no override, loaded: no, running: no"
  has "ca.cashcast.sync.default (retired): definition: present, disabled: yes, loaded: no, running: no"
  printf 'definition fixture\n' > "$definition"
  cp "$definition" "$T/agents-before/"
  try sync status; code_is 1
  has "ca.cashcast.sync.alex: definition: present, disabled: no override, loaded: no, running: no"
  JOB_STATE=disabled try sync status; code_is 1
  has "ca.cashcast.sync.alex: definition: present, disabled: yes, loaded: no, running: no"
  JOB_STATE=loaded try sync status; code_is 1
  has "ca.cashcast.sync.alex: definition: present, disabled: no, loaded: yes, running: no"
  JOB_STATE=running try sync status; code_is 1
  has "ca.cashcast.sync.alex: definition: present, disabled: no, loaded: yes, running: yes"
  JOB_STATE=unknown try sync status; code_is 1
  has "ca.cashcast.sync.alex: definition: present, disabled: unknown, loaded: unknown, running: unknown"

  diff -r "$T/agents-before" "$agents"
  diff -r "$T/private-before" "$PRIVATE"

  local data
  data="$(home alex)/data"
  mkdir -p "$data"
  printf '{}\n' > "$data/invest-plan-input.json"
  printf '{}\n' > "$data/net-total-input.json"
  printf '[]\n' > "$data/net-total-history.json"
  cp -Rp "$PRIVATE" "$T/private-existing-before"
  try sync status; code_is 1
  diff -r "$T/private-existing-before" "$PRIVATE"
  [ ! -e "$T_UNEXPECTED" ] || fail "status attempted an unexpected command"
}

run_test us21_status_reports_independent_scheduler_states_without_writes
run_test us21_happy_status_lists_each_target_and_how_to_turn_it_on
run_test us21_error_notion_without_its_consent_says_so
