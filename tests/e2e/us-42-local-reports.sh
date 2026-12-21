#!/usr/bin/env bash
# shellcheck disable=SC2034  # OUT and CODE are read by the lib.sh checks
# US-42: the weekly report and the strategy are views of the local web app, and the
# weekly sync status reads the same in the CLI and in the app. Only this computer.
source "$(dirname "$0")/lib.sh"
need curl

start() { web_start || { [ $? -eq 2 ] && skip "this sandbox does not allow a local port"; }; }

us42_happy_status_matches_between_cli_and_web() {
  # No MoneyWiz app on this scratch HOME: the status must not read a real database.
  export HOME="$T/home"; mkdir -p "$HOME"
  setup_person
  start
  ok weekly --status --json
  local cli="$OUT"
  jq -e '.overall.finished == false and (.checks | length > 0)' <<< "$cli" > /dev/null || fail "the CLI status is not a status object"
  ok weekly --status
  [[ "$(head -n1 <<< "$OUT")" == "Weekly sync: not finished, "* ]] || fail "first line: $(head -n1 <<< "$OUT")"
  web_get "/api/weekly?user=alex" "$TOKEN"
  OUT="$BODY"; eq "$STATUS" 200
  eq "$(jq -r '.status.overall.line' <<< "$BODY")" "$(jq -r '.overall.line' <<< "$cli")"
  eq "$(jq -c '[.status.checks[] | [.id, .state]]' <<< "$BODY")" "$(jq -c '[.checks[] | [.id, .state]]' <<< "$cli")"
  # Nothing unread passes: every unknown check says why.
  jq -e '[.status.checks[] | select(.state == "unknown" and (.why | length) == 0)] | length == 0' <<< "$BODY" > /dev/null || fail "an unknown check has no reason"
  web_get "/api/strategy?user=alex" "$TOKEN"
  OUT="$BODY"; eq "$STATUS" 200
  jq -e '.sections | length > 0' <<< "$BODY" > /dev/null || fail "no strategy sections"
  stop_pid "$WEB_PID"
}

us42_privacy_reports_need_the_token_and_load_nothing_external() {
  ok users add alex --province ON
  start
  web_get "/api/weekly?user=alex"; eq "$STATUS" 401
  web_get "/api/strategy?user=alex"; eq "$STATUS" 401
  # The built page may load only from this computer (the CSP) and names no outside address.
  if [ -d "$ROOT/web/dist" ]; then
    local hit
    hit="$(grep -rhoE '(src|href)="https?://[^"]+"' "$ROOT/web/dist/index.html" || true)"
    [ -z "$hit" ] || fail "the page loads from the internet: $hit"
  fi
  stop_pid "$WEB_PID"
}

us42_error_the_weekly_link_line_holds_no_token() {
  ok users add alex --province ON
  ok config set weekly.standalone_file true
  ok config
  [[ "$OUT" == *"weekly.standalone_file"* ]] || fail "the setting is not listed"
  [[ "$OUT" != *"#t="* ]] || fail "a token in the config output"
}

run_test us42_happy_status_matches_between_cli_and_web
run_test us42_privacy_reports_need_the_token_and_load_nothing_external
run_test us42_error_the_weekly_link_line_holds_no_token
