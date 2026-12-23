#!/usr/bin/env bash
# Hosted CI: run one part of the gate, so a freeze ends with a log.
#   scripts/ci-part.sh NAME     NAME is one of `scripts/check.sh parts`
#
# On a GitHub runner it runs `scripts/check.sh part NAME`:
#   - inside a systemd scope with a memory limit below the runner's RAM and no swap, so the
#     kernel kills one process (and prints it) instead of the whole runner freezing;
#   - with a time limit (CI_PART_MINUTES, default 20) that lists the busiest processes first;
#   - and prints memory, process count and disk before and after, with the peaks of the part.
# The limit is a guard: the freezes seen so far were a `kill` that ended every process of the
# runner (tests/repo/no-group-kill.sh), not memory. Anywhere else (a Mac, a laptop) it runs the
# part plain. Variables: CI_PART_MEM_GB (default 11, of the 16 GB a hosted runner has),
# CI_PART_MINUTES.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
self="$PWD/scripts/ci-part.sh"

snapshot() { # snapshot LABEL: one line each for memory, processes and disk
  command -v free >/dev/null 2>&1 || return 0
  echo "ci-part: $1: $(free -m | awk '/^Mem:/{printf "memory used %d of %d MB (%d MB available)", $3, $2, $7}'
    free -m | awk '/^Swap:/{printf ", swap used %d of %d MB", $3, $2}')"
  echo "ci-part: $1: $(ps -e --no-headers | wc -l) processes; disk free $(df -h --output=avail / | tail -1 | tr -d ' ') on /"
}

if [ "${1:-}" = --inner ]; then
  part="${2:?part name}"
  minutes="${CI_PART_MINUTES:-20}"
  cg=""
  if [ -n "${CI_PART_SCOPED:-}" ] && [ -r /proc/self/cgroup ]; then
    cg="/sys/fs/cgroup$(sed -n 's/^0:://p' /proc/self/cgroup)"
    [ -r "$cg/memory.stat" ] || cg=""
  fi
  tmp="$(mktemp -d)"
  start=$(date +%s)
  sampler=""
  if [ -n "$cg" ]; then
    # Anonymous memory is what a process holds; the cgroup peak also counts file cache, which the
    # kernel drops when it needs room. One small file read every 5 seconds.
    (
      max_anon=0; max_tasks=0
      while sleep 5; do
        a=$(awk '/^anon /{print int($2/1048576)}' "$cg/memory.stat" 2>/dev/null) || a=0
        t=$(cat "$cg/pids.current" 2>/dev/null) || t=0
        [ "${a:-0}" -gt "$max_anon" ] && max_anon=$a
        [ "${t:-0}" -gt "$max_tasks" ] && max_tasks=$t
        echo "$max_anon $max_tasks" > "$tmp/peaks"
      done
    ) &
    sampler=$!
  fi
  scripts/check.sh part "$part" &
  child=$!
  # The time limit: at the limit, list the busiest processes, then stop the part.
  (
    sleep $((minutes * 60))
    echo "::error::ci-part $part ran past $minutes minutes; busiest processes:"
    ps -eo pid,ppid,pgid,pcpu,rss,etime,args --sort=-pcpu | head -30 | cut -c1-220
    snapshot "at the time limit"
    pkill -TERM -P "$child" 2>/dev/null
    kill -TERM "$child" 2>/dev/null
  ) &
  watchdog=$!
  wait "$child"
  code=$?
  kill "$watchdog" 2>/dev/null
  [ -z "$sampler" ] || kill "$sampler" 2>/dev/null
  echo "ci-part: $part exit $code after $(( $(date +%s) - start )) s"
  if [ -n "$cg" ]; then
    peak=$(awk '{print int($1/1048576)}' "$cg/memory.peak" 2>/dev/null)
    swap=$(awk '{print int($1/1048576)}' "$cg/memory.swap.peak" 2>/dev/null)
    oom=$(awk '/^oom_kill /{print $2}' "$cg/memory.events" 2>/dev/null)
    tpeak=$(cat "$cg/pids.peak" 2>/dev/null)
    read -r anon tasks < "$tmp/peaks" 2>/dev/null || { anon="?"; tasks="?"; }
    echo "ci-part: $part peaks: memory ${peak:-?} MB (cgroup, includes file cache), anonymous ${anon} MB (sampled each 5 s), tasks ${tpeak:-$tasks}, swap ${swap:-?} MB; processes killed for memory: ${oom:-?}; limit $(awk '{print int($1/1048576)}' "$cg/memory.max" 2>/dev/null) MB"
  fi
  snapshot "after $part"
  if [ "$code" -ne 0 ] && command -v dmesg >/dev/null 2>&1; then
    sudo -n dmesg 2>/dev/null | grep -i -E 'out of memory|oom-kill|killed process' | tail -5 | sed 's/^/ci-part: kernel: /'
  fi
  rm -rf "$tmp"
  exit "$code"
fi

part="${1:?usage: scripts/ci-part.sh NAME (one of: $(scripts/check.sh parts | tr '\n' ' '))}"
snapshot "before $part"
limit_gb="${CI_PART_MEM_GB:-11}"
if [ "$(uname -s)" = Linux ] && [ -n "${GITHUB_ACTIONS:-}" ] && command -v systemd-run >/dev/null 2>&1; then
  scope=(sudo -n -E systemd-run --scope --quiet --collect "--uid=$(id -u)" "--gid=$(id -g)"
         -p "MemoryMax=${limit_gb}G" -p MemorySwapMax=0)
  # sudo -E keeps the job's variables but sudo sets its own PATH and HOME: pass them again.
  inner=(env "PATH=$PATH" "HOME=$HOME" CI_PART_SCOPED=1 "$self" --inner "$part")
  if why=$("${scope[@]}" -- true 2>&1); then
    echo "ci-part: $part runs in a scope limited to ${limit_gb} GB of memory, no swap"
    "${scope[@]}" -- "${inner[@]}"
    exit $?
  fi
  echo "::warning::ci-part: no memory limit for $part (the scope did not start: $(echo "$why" | head -1))"
fi
exec "$self" --inner "$part"
