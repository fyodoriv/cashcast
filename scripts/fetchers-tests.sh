#!/usr/bin/env bash
# Runs the fetchers tests in one of three sets (from fetchers/):
#   scripts/fetchers-tests.sh plain    files listed in fetchers/test/no-browser.txt (no Chrome)
#   scripts/fetchers-tests.sh browser  every other test file (real Chrome)
#   scripts/fetchers-tests.sh all      both (what `pnpm test` and the hosted job run)
# `list plain|browser` prints the file names instead. No test is dropped: plain + browser = all.
set -euo pipefail
cd "$(dirname "$0")/../fetchers"
set_name="${1:-all}"
list="test/no-browser.txt"
plain=()
while IFS= read -r l; do
  case "$l" in '' | '#'*) continue ;; esac
  plain+=("test/$l")
done < "$list"
browser=()
for f in test/*.test.ts; do
  hit=""
  for p in ${plain[@]+"${plain[@]}"}; do [ "$p" = "$f" ] && hit=1; done
  [ -n "$hit" ] || browser+=("$f")
done
if [ "$set_name" = list ]; then
  case "${2:-}" in plain) printf '%s\n' "${plain[@]}" ;; browser) printf '%s\n' "${browser[@]}" ;; *) echo "usage: fetchers-tests.sh list plain|browser" >&2; exit 2 ;; esac
  exit 0
fi
case "$set_name" in
  plain) files=("${plain[@]}") ;;
  browser) files=("${browser[@]}") ;;
  all) files=("${plain[@]}" "${browser[@]}") ;;
  *) echo "usage: fetchers-tests.sh plain|browser|all" >&2; exit 2 ;;
esac
exec node --test --test-concurrency=4 "${files[@]}"
