#!/usr/bin/env bash
# The repo tests never touch the repo a git hook points at (GIT_DIR).
set -euo pipefail
if [ -n "${HOOK_ENV_INNER:-}" ]; then
  git init -q "$HOOK_ENV_INNER/scratch"
  [ -d "$HOOK_ENV_INNER/scratch/.git" ] || { echo "FAIL hook-env: the scratch repo went elsewhere"; exit 1; }
  exit 0
fi
tmp="$(mktemp -d "${TMPDIR:-/tmp}/hook-env.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
git init -q "$tmp/real"
before="$(cat "$tmp/real/.git/config")"
HOOK_ENV_INNER="$tmp" GIT_DIR="$tmp/real/.git" bash "$(dirname "$0")/run.sh" hook-env >/dev/null
[ "$(cat "$tmp/real/.git/config")" = "$before" ] || { echo "FAIL hook-env: the hook's repo was changed"; exit 1; }
echo "ok hook-env a repo test started by a git hook leaves that repo alone"
