#!/usr/bin/env bash
# Owner rule "labels, never ids" (2026-12-22) for the web app: no text in the
# web test fixture (what the engine serves) holds the id of an account or a
# card of the synthetic profile. Ids may stand only in fields a program reads:
# keys named `id`, or ending in `Id` (`fromId`, `toId`).
set -euo pipefail
cd "$(dirname "$0")/../.."
fixture=web/src/test/fixture.json
ids="$(awk '
  /^\[\[/ { keep = ($0 ~ /^\[\[(banking\.accounts|wallet\.cards)\]\]/); next }
  keep && /^id[ \t]*=/ { gsub(/^id[ \t]*=[ \t]*"|".*$/, ""); print }
' tests/parity/fixture/profile.toml)"
bad=0
for id in $ids; do
  hit="$(jq -r --arg id "$id" '
    [paths(type == "string") as $p
     | select(($p | map(tostring) | last) as $k | ($k == "id" or ($k | test("Id$"))) | not)
     | select(getpath($p) | test("(^|[^A-Za-z0-9_-])" + $id + "([^A-Za-z0-9_-]|$)"))
     | ($p | map(tostring) | join("."))] | first // empty' "$fixture")"
  if [ -n "$hit" ]; then
    echo "FAIL: web fixture field '$hit' shows the id '$id' where a label belongs (Labels::label in engine/src/labels.rs)" >&2
    bad=1
  fi
done
[ "$bad" -eq 0 ] || exit 1
echo "ok no component text in the web fixture holds an account or card id"
