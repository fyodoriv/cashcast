#!/usr/bin/env bash
# Check the local task routing without a GitHub token.
set -euo pipefail
cd "$(dirname "$0")/.."
if ! yq -e '.task_backend == "github-issues" and .repo == "fyodoriv/cashcast"' Agentfile.yaml >/dev/null; then
  echo "Set the GitHub Issues backend and repo in Agentfile.yaml." >&2
  exit 1
fi
if ! cmp -s TASKS.md - <<'POINTER'
# Tasks

Track work in [GitHub Issues](https://github.com/fyodoriv/cashcast/issues).
POINTER
then
  echo "Keep TASKS.md as the three-line pointer to GitHub Issues." >&2
  exit 1
fi
