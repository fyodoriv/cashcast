#!/usr/bin/env bash
# Git updates are explicit and only fast-forward clean checkouts.
set -euo pipefail
# A git hook leaves GIT_DIR set; here it would make `git init` rewrite the real repo (core.bare).
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR GIT_PREFIX
cd "$(dirname "$0")/../.."
tmp="$(mktemp -d "${TMPDIR:-/tmp}/auto-update.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
g() { git -c core.hooksPath=/dev/null -c user.name=t -c user.email=t@users.noreply.github.com "$@"; }

# An "origin" with the launcher and a fake engine that prints its commit.
mkdir -p "$tmp/origin/bin" "$tmp/origin/engine/target/release"
cp bin/cashcast "$tmp/origin/bin/cashcast"
printf '/engine/target/\n/private/\n' > "$tmp/origin/.gitignore"
echo one > "$tmp/origin/VERSION"
g -C "$tmp/origin" init -q -b main
g -C "$tmp/origin" add -A && g -C "$tmp/origin" commit -qm "feat: one"

clone() { # clone <dir>: a user's checkout with a built fake engine
  g clone -q "$tmp/origin" "$1"
  mkdir -p "$1/engine/target/release"
  printf '#!/bin/sh\ncat "%s/VERSION"\n' "$1" > "$1/engine/target/release/cashcast-engine"
  chmod +x "$1/engine/target/release/cashcast-engine"
}
run() { (cd "$1" && HOME="$tmp/home" CASHCAST_PRIVATE="$1/private" PATH="$tmp/bin:/usr/bin:/bin" bin/cashcast "${@:2}" 2>"$tmp/err"); }
bump() { echo "$1" > "$tmp/origin/VERSION"; g -C "$tmp/origin" commit -qam "feat: $1"; }

mkdir -p "$tmp/home/Library/LaunchAgents" "$tmp/bin"
printf '#!/bin/sh\n[ "$1" != --version ] || echo "cargo fixture"\n' > "$tmp/bin/cargo"
printf '#!/bin/sh\ntouch "%s/unexpected-launchctl"\nexit 99\n' "$tmp" > "$tmp/bin/launchctl"
chmod +x "$tmp/bin/"*
printf '%s\n' 'retired definition fixture' > "$tmp/home/Library/LaunchAgents/ca.cashcast.sync.default.plist"
cp -R "$tmp/home/Library/LaunchAgents" "$tmp/agents-before"
agents_unchanged() {
  diff -r "$tmp/agents-before" "$tmp/home/Library/LaunchAgents"
  [ ! -e "$tmp/unexpected-launchctl" ]
}
clone "$tmp/a"
bump two
out="$(run "$tmp/a")"
[ "$(cat "$tmp/a/VERSION")" = one ] || { echo "FAIL manual update: bare launcher updated the checkout"; exit 1; }
[[ "$out" == *"cashcast start"* ]] || { echo "FAIL launcher: bare usage did not point to explicit start"; exit 1; }
out="$(run "$tmp/a" --user alex)"
[[ "$out" == *"cashcast start"* ]] || { echo "FAIL launcher: profile option without a command called the engine"; exit 1; }
[ ! -e "$tmp/a/private" ] || { echo "FAIL launcher: bare usage created private state"; exit 1; }
for cmd in status start doctor; do
  run "$tmp/a" "$cmd" >/dev/null
  [ "$(cat "$tmp/a/VERSION")" = one ] || { echo "FAIL manual update: $cmd updated the checkout"; exit 1; }
  agents_unchanged
done
echo "ok bare launcher, status, start and doctor leave the checkout and LaunchAgents alone"

run "$tmp/a" update
[ "$(cat "$tmp/a/VERSION")" = two ]
grep -q "Updated cashcast" "$tmp/err"
agents_unchanged
rm "$tmp/home/Library/LaunchAgents/ca.cashcast.sync.default.plist"
run "$tmp/a" update
[ -z "$(ls -A "$tmp/home/Library/LaunchAgents")" ]
[ ! -e "$tmp/unexpected-launchctl" ]
echo "ok explicit update fast-forwards without changing LaunchAgents"

clone "$tmp/b"
echo local > "$tmp/b/VERSION"
bump three
run "$tmp/b" update
[ "$(cat "$tmp/b/VERSION")" = local ]
grep -q "local changes" "$tmp/err"
echo "ok explicit update leaves local changes alone"

clone "$tmp/c"
echo mine > "$tmp/c/VERSION"
g -C "$tmp/c" commit -qam "feat: mine"
bump four
run "$tmp/c" update
[ "$(cat "$tmp/c/VERSION")" = mine ]
grep -q "commits that" "$tmp/err"
echo "ok explicit update leaves local commits alone"
