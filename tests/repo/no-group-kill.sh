#!/usr/bin/env bash
# no-group-kill: nothing starts the `kill` program with a process group.
# On Ubuntu 24.04 (procps 4.0.4) `kill -KILL -12345` reads the number as an option and keeps the
# first digit only, so it runs kill(-1, SIGKILL): it ends every process of the user. On a CI
# runner that was the runner itself, so a gate froze with no log when a pid began with 1.
# The engine stops a group with `core::procgroup::stop_group` (killpg). In scripts, a group goes
# after `--` (`kill -s TERM -- -PID`), which is the form every `kill` reads the same way.
set -euo pipefail
cd "$(dirname "$0")/../.."
fail() { echo "FAIL: $*" >&2; exit 1; }

# 1. Rust: the `kill` program is only used as `kill -0 PID` (is it running?), never for a group.
while IFS=: read -r file line _; do
  call="$(sed -n "${line},$((line + 4))p" "$file")"
  grep -qE '\.args\(\["-0", ' <<< "$call" \
    || fail "$file:$line starts the kill program for more than \`-0 PID\`: use core::procgroup::stop_group"
done < <(grep -rn 'Command::new("kill")' engine/src || true)
echo "ok the engine starts the kill program only to ask whether a pid runs"

# 2. Shell, workflows and the download scripts: a negative pid after a signal needs `--` first.
#    (`kill -TERM -123`, `kill -s KILL -$pgid`, `process.kill(-pid)`.)
bad="$(grep -rnE '(^|[^a-z_.])kill +(-s +)?-?[A-Za-z0-9]+ +-[0-9$"{]|process\.kill\(-' \
  --include='*.sh' --include='*.yml' --include='*.yaml' --include='*.ts' --include='*.js' \
  --exclude-dir=node_modules --exclude-dir=target --exclude-dir=.git --exclude-dir=private \
  --exclude='no-group-kill.sh' . || true)"
[ -z "$bad" ] || fail "a kill with a negative pid and no \`--\` (procps reads it as kill -1):
$bad"
echo "ok no script kills a group without --"

# 3. The test itself catches the bad forms (the pattern is checked on fixed lines).
for line in 'kill -KILL -$pgid' 'kill -TERM -12345' 'kill -s KILL -"$g"' 'process.kill(-pid, "SIGTERM")'; do
  grep -qE '(^|[^a-z_.])kill +(-s +)?-?[A-Za-z0-9]+ +-[0-9$"{]|process\.kill\(-' <<< "$line" \
    || fail "the pattern no longer catches: $line"
done
for line in 'kill -s TERM -- -123' 'kill -0 "$pid"' 'kill "$pid"' 'pkill -P "$gate"'; do
  ! grep -qE '(^|[^a-z_.])kill +(-s +)?-?[A-Za-z0-9]+ +-[0-9$"{]|process\.kill\(-' <<< "$line" \
    || fail "the pattern wrongly catches: $line"
done
echo "ok the pattern catches the bad forms and passes the good ones"
