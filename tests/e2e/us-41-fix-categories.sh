#!/usr/bin/env bash
# shellcheck disable=SC2034  # OUT and CODE are read by the lib.sh checks
# US-41: fix the category of each MoneyWiz row that needs a decision, in the
# local web app. The rows are private: only the owner's page gets them, behind
# the token. Picks become the edits file (applied by `moneywiz edit`) and
# remembered decisions in cashcast.toml. Synthetic rows carry a canary.
source "$(dirname "$0")/lib.sh"
need curl
need jq

start() { web_start || { [ $? -eq 2 ] && skip "this sandbox does not allow a local port"; }; }

# web_post PATH JSON [TOKEN]: sets STATUS and BODY.
web_post() {
  local f="$T/body"
  STATUS="$(curl -s -o "$f" -w '%{http_code}' --max-time 60 -X POST -H 'Content-Type: application/json' \
    ${3:+-H "X-Cashcast-Token: $3"} --data "$2" "http://127.0.0.1:$PORT$1")"
  BODY="$(cat "$f")"
}

batch() {
  cat << 'EOF'
{"edits": [{"gid": "g1", "account": "Acct CANARY", "day": "2026-03-04", "cents": 1234,
  "text": "Shop CANARY", "category": "Food/Groceries"}],
 "accepted": [{"gid": "g9", "reason": "not a refund"}]}
EOF
}

us41_happy_picks_become_an_edits_file_and_a_remembered_decision() {
  ok users add alex --province ON
  start
  web_post "/api/fix-categories/stage?user=alex" "$(batch)" "$TOKEN"
  eq "$STATUS" 200
  eq "$(jq -r '"\(.edits) \(.remembered)"' <<< "$BODY")" "1 1"
  local edits="$(home alex)/inbox/moneywiz-edits.toml"
  [ -f "$edits" ] || fail "no edits file in the inbox"
  eq "$(mode "$edits")" "600"
  grep -q 'set_category = "Food/Groceries"' "$edits" || fail "the edits file holds no category pick"
  grep -q '"g9" = ".*: not a refund"' "$(home alex)/cashcast.toml" || fail "the decision was not remembered"
  # The batch is staged again as a preview is repeated: the view's own file is replaced.
  web_post "/api/fix-categories/stage?user=alex" "$(batch)" "$TOKEN"
  eq "$STATUS" 200
  local digest
  digest="$(jq -er .digest <<< "$BODY")"
  web_post "/api/actions/moneywiz?user=alex" '{"values":{"action":"edit"},"confirm":false}' "$TOKEN"
  eq "$STATUS" 400
  web_post "/api/actions/moneywiz?user=alex" "{\"values\":{\"action\":\"edit\",\"dry_run\":true,\"expect_edits\":\"$digest\"},\"confirm\":false}" "$TOKEN"
  eq "$STATUS" 200
  jq -e '.argv | index("--dry-run") != null' <<< "$BODY" >/dev/null || fail "not a preview"
  # The list holds no remembered row and, with no MoneyWiz here, says why instead of rows.
  web_get "/api/fix-categories?user=alex" "$TOKEN"
  eq "$STATUS" 200
  jq -e 'has("error") or has("rows")' <<< "$BODY" > /dev/null || fail "neither rows nor a reason"
  # A second read answers the same, and a failed read is not kept as a success.
  local first="$BODY"
  web_get "/api/fix-categories?user=alex" "$TOKEN"
  eq "$STATUS" 200
  eq "$BODY" "$first"
  stop_pid "$WEB_PID"
}

us41_error_needs_the_token_never_overwrites_and_keeps_rows_out_of_output() {
  ok users add alex --province ON
  start
  web_get "/api/fix-categories?user=alex"; eq "$STATUS" 401
  web_post "/api/fix-categories/stage?user=alex" "$(batch)"; eq "$STATUS" 401
  [ ! -f "$(home alex)/inbox/moneywiz-edits.toml" ] || fail "a refused request wrote a file"
  # An edits file the owner wrote is never replaced.
  printf '# mine\n' > "$(home alex)/inbox/moneywiz-edits.toml"
  web_post "/api/fix-categories/stage?user=alex" "$(batch)" "$TOKEN"
  eq "$STATUS" 400
  [[ "$BODY" == *moneywiz-edits.toml* ]] || fail "the reason does not name the file"
  eq "$(cat "$(home alex)/inbox/moneywiz-edits.toml")" "# mine"
  # A pick with no category, or an unknown field, is refused.
  rm "$(home alex)/inbox/moneywiz-edits.toml"
  web_post "/api/fix-categories/stage?user=alex" '{"edits": [{"gid": "g1", "account": "A", "day": "2026-03-04", "cents": 1, "text": "t", "category": " "}]}' "$TOKEN"
  eq "$STATUS" 400
  web_post "/api/fix-categories/stage?user=alex" '{"edits": [], "oops": 1}' "$TOKEN"
  eq "$STATUS" 400
  [[ "$BODY" != *CANARY* ]] || fail "an error quoted a row"
  if [ -d "$(home alex)/logs" ]; then
    ! grep -rq CANARY "$(home alex)/logs" || fail "a row reached the logs"
  fi
  stop_pid "$WEB_PID"
}

run_test us41_happy_picks_become_an_edits_file_and_a_remembered_decision
run_test us41_error_needs_the_token_never_overwrites_and_keeps_rows_out_of_output
