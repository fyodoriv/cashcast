#!/usr/bin/env bash
# Repo-wide checkup: the whole health picture in one command, open work first.
# Fast on a quiet day (the gate is cached by input hash), full when anything changed.
# Run it before a work session and in the monthly checkup (RECURRING.md).
set -uo pipefail
cd "$(dirname "$0")/.."

rc=0
blockers=()
section() { printf '\n== %s\n' "$1"; }

section "Open work (your PRs, unmerged branches, uncommitted files)"
open_work="${WRAP_UP_SKILL:-$HOME/.claude/skills/wrap-up}/scripts/open-work.sh"
if [ -f "$open_work" ]; then
  if ! bash "$open_work" .; then
    rc=1
    blockers+=('<li>Open work. Resolve conflicts, fix red checks and address review comments before merging. See the wrap-up skill.</li>')
    echo "-> finish these first: conflicts, red checks, review comments, then merge (wrap-up skill, \"Continue open work\")"
  fi
else
  git status --short
  if command -v gh >/dev/null 2>&1; then gh pr list --author @me --state open || true; fi
  echo "(wrap-up skill not installed; showed git status and your open PRs)"
fi

section "Health"
if ! scripts/doctor.sh; then
  rc=1
  blockers+=('<li>Health check failed. Run <code>scripts/doctor.sh</code> and fix the reported problems.</li>')
fi

section "Gate (cached by input hash; NO_CACHE=1 forces a full run)"
if ! scripts/check.sh; then
  rc=1
  blockers+=('<li>Repo gate failed. Run <code>scripts/check.sh</code> and fix the failing steps.</li>')
fi

section "Broken stories (app errors by story, last 30 days, all users; content-free)"
shopt -s nullglob
logs=(private/errors.jsonl private/logs/errors.jsonl private/users/*/logs/errors.jsonl)
if [ ${#logs[@]} -gt 0 ]; then
  since=$(( $(date +%s) - 30 * 86400 ))
  broken="$(cat "${logs[@]}" | awk -v s="$since" -F'"ts": ' '{split($2,a,","); if (a[1]+0 > s) print}' \
    | grep -oE '"story": "[^"]+"' | sort | uniq -c | sort -rn || true)"
  if [ -n "$broken" ]; then echo "$broken"; echo "-> each one is a P0 task"; else echo "none"; fi
else
  echo "no error logs"
fi
if [ -f .metrics/events.jsonl ]; then
  grep '"ok":false' .metrics/events.jsonl | grep -oE '"name":"[^"]+"' | sort | uniq -c | sort -rn | head -5 || true
fi

section "Speed"
scripts/metrics.sh

section "Open P0 issues"
if command -v gh >/dev/null 2>&1 && issues="$(gh issue list --repo fyodoriv/cashcast \
    --state open --label P0 --limit 1000 --json number,title \
    --jq '.[] | "- #\(.number) \(.title)"' 2>/dev/null)"; then
  printf '%s\n' "${issues:-No open P0 issues.}"
else
  echo "P0 issues unavailable. See https://github.com/fyodoriv/cashcast/issues."
fi

section "Monthly requirements audit"
skill="${NEW_PROJECT_SKILL:-$HOME/.claude/skills/new-project}"
if [ -x "$skill/scripts/audit-due.sh" ]; then
  if "$skill/scripts/audit-due.sh" .; then
    echo "-> run it: $skill/references/requirements-map.md, section 4"
  fi
else
  echo "new-project skill not installed; skipped"
fi

printf '\ncheckup: %s\n' "$([ "$rc" = 0 ] && echo healthy || echo "needs work (see above)")"

# Only fixed messages go into the local report. Keep command output in the terminal.
write_report() (
  umask 077
  local report_dir verdict
  report_dir="$(mktemp -d "${TMPDIR:-/tmp}/cashcast-checkup.XXXXXXXX")" || return 1
  if [ "$rc" -eq 0 ]; then
    verdict="Healthy"
  else
    verdict="Needs work"
  fi

  {
    cat <<'HTML'
<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>Cashcast checkup</title>
<style>
HTML
    cat web/src/palette.css || return 1
    cat <<'HTML'
body { margin: 6vh auto; max-width: 42rem; padding: 0 1rem; font: 1rem/1.55 system-ui }
h1 { margin-bottom: 0 }
strong { padding: .25rem .6rem; background: var(--accent-soft); border-radius: .4rem }
h2 { margin-top: 2rem; font-size: 1.25rem }
ul { padding-left: 1.3rem }
li { margin-bottom: .8rem }
code { overflow-wrap: anywhere }
</style></head>
HTML
    printf '<body><main><h1>Cashcast checkup</h1><p><strong>%s</strong></p>\n' "$verdict"
    printf '<h2>Blockers and next steps</h2>\n'
    if [ "$rc" -eq 0 ]; then
      printf '<p>No blocking checks failed.</p>\n'
    else
      printf '<ul>\n'
      printf '%s\n' "${blockers[@]}"
      printf '</ul><p>Run <code>scripts/checkup.sh</code> again after the fixes.</p>\n'
    fi
    printf '<p>See the terminal for open work, story errors, speed, P0 tasks and the monthly audit.</p>\n'
    printf '</main></body></html>\n'
  } > "$report_dir/checkup.html" || return 1
  printf 'Report: %s/checkup.html\n' "$report_dir"
)

if ! write_report; then
  echo "checkup: could not write the local HTML report" >&2
  rc=1
fi
exit "$rc"
