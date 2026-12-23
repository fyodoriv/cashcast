#!/usr/bin/env bash
# labels-guard.sh DIR: owner rule "labels, never ids" (2026-12-22).
# Every output in DIR (one *.out per command of tests/parity/commands.txt, run
# on the synthetic user) must show a name, never a profile id of an account or
# a card. An id may stand only in a command line a person types (a line with
# `cashcast` or `--balance`) or in a field that only a program reads (`"id":`,
# `"fromId":`, `"toId":`). The message names the command and the id.
set -euo pipefail
dir="$1"
profile="$(cd "$(dirname "$0")" && pwd)/fixture/profile.toml"
ids="$(awk '
  /^\[\[/ { keep = ($0 ~ /^\[\[(banking\.accounts|wallet\.cards)\]\]/); next }
  keep && /^id[ \t]*=/ { gsub(/^id[ \t]*=[ \t]*"|".*$/, ""); print }
' "$profile")"
bad=0
for f in "$dir"/*.out; do
  [ -e "$f" ] || continue
  for id in $ids; do
    hit="$(grep -naE -- "(^|[^A-Za-z0-9_-])$id([^A-Za-z0-9_-]|$)" "$f" \
      | grep -avE 'cashcast|--balance|"(id|fromId|toId)"[ \t]*:' | head -1 || true)"
    if [ -n "$hit" ]; then
      cmd="$(basename "$f" .out)"
      echo "labels-guard: command '${cmd#*-}' shows the id '$id' where a label belongs (line ${hit%%:*}). Use Labels::label from engine/src/labels.rs." >&2
      bad=1
    fi
  done
done
exit $((bad * 3))
