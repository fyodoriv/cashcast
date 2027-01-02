#!/usr/bin/env bash
# US-40: `fetch run` downloads a bank's exports with a script, so no AI model
# reads the bank pages. Here the real fetcher (fetchers/, Playwright with
# Chrome) runs against synthetic copies of the pages: no request leaves the
# computer. It checks the files land in the inbox, the balances that match
# their download are saved, a balance that does not match is refused, and no
# page text reaches the output.
source "$(dirname "$0")/lib.sh"

need_fetchers() {
  if [ ! -d "$ROOT/fetchers/node_modules/playwright-core" ]; then
    [ -z "${CI:-}" ] || fail "fetchers/node_modules is missing: run pnpm install in fetchers/"
    skip "fetchers not installed (run scripts/setup.sh)"
  fi
}

# site SERVICE: synthetic pages for SERVICE in $T/pages, served by the fetcher.
site() {
  node "$ROOT/fetchers/test/write-fixtures.ts" "$1" "$T/pages"
  export CASHCAST_FETCH_FIXTURES="$T/pages" CASHCAST_BROWSER_PROFILES="$T/browser"
}

person() {
  ok users add alex --province ON
  printf '\n[fetch.cibc.accounts]\n"7890" = "alpha-chequing"\n"1234" = "alpha-visa"\n' >> "$(home alex)/cashcast.toml"
  ok config set fetch.scripts cibc
  grant alex "$@"
}

us40_happy_downloads_and_keeps_balances_that_match() {
  need_fetchers
  person actions:site-fetch agent:aggregates
  site cibc
  # The downloads' closing balances equal the ones on the page.
  sed -i.bak 's/<BALAMT>12.34/<BALAMT>1000.00/' "$T/pages/www.cibconline.cibc.com/export-a1.qfx"
  sed -i.bak 's/<BALAMT>12.34/<BALAMT>-50.25/' "$T/pages/www.cibconline.cibc.com/export-a2.qfx"
  ok fetch run --today 2026-12-31
  has "cibc: done" "2 of 2 bank and card balances match the download" "1 of 1 done"
  ls "$(home alex)/inbox" | grep -q '^cibc-.*-2026-' || fail "no cibc file in the inbox"
  jq -e '.cibc.accounts | map(.profile) | index("alpha-chequing")' "$(home alex)/data/site-balances.json" > /dev/null \
    || fail "alpha-chequing is not among the checked balances"
  [ ! -e "$(home alex)/data/fetch/cibc-balances.json" ] || fail "the raw balances file was kept"
  event_any alex '.event == "fetch_run" and .service == "cibc" and .result == "ok" and .verified == 2'
  ok fetch downloads
  has "cibc: saved to inbox:"
  [ -z "$(ls -A "$(home alex)/downloads")" ] || fail "a run left a folder in downloads/"
  no_canary_on_disk alex
}

us40_error_refuses_a_balance_that_does_not_match_and_needs_consent() {
  need_fetchers
  person
  site cibc
  try fetch run; code_not0; has "actions:site-fetch"
  grant alex actions:site-fetch
  ok fetch run
  has "cibc: done" "account Alpha chequing: not used (the page and the download disagree)" "account Alpha visa: not used"
  lacks 7890 1234
  [ ! -e "$(home alex)/data/site-balances.json" ] \
    || jq -e '(.cibc.accounts // []) | length == 0' "$(home alex)/data/site-balances.json" > /dev/null \
    || fail "a refused balance was saved"
  event_any alex '.event == "fetch_run" and .service == "cibc" and .refused == 2'
  no_canary_on_disk alex
}

us40_happy_attended_batch() {
  need_fetchers
  person actions:site-fetch
  ok config set fetch.scripts cibc,td
  site td
  site cibc
  ok fetch run td,cibc,td --headed
  has "td: done" "cibc: done" "2 of 2 done"
  for svc in td cibc; do
    event_any alex ".event == \"fetch_run\" and .service == \"$svc\" and .result == \"ok\" and .headed"
    [ ! -e "$(home alex)/data/fetch/$svc-balances.json" ] || fail "temporary balances kept"
  done
  [ ! -e "$T/browser" ] || fail "attended batch created a saved profile"
  no_canary_on_disk alex
}

run_test us40_happy_attended_batch
run_test us40_happy_downloads_and_keeps_balances_that_match
run_test us40_error_refuses_a_balance_that_does_not_match_and_needs_consent
