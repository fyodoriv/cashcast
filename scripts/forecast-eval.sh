#!/usr/bin/env bash
# Public eval of the forecast learning loop (decision 0023).
# Seeded synthetic households: steady, seasonal, level shift, lumpy, noisy, and
# worlds where no method is better. Prints accuracy, 80 % coverage, right and
# wrong switches beside the naive baseline, writes docs/evals/net-worth-forecast.md
# and exits 1 when a pre-registered success line fails. No real data is read.
#   scripts/forecast-eval.sh
set -euo pipefail
cd "$(dirname "$0")/.."
FORECAST_EVAL_WRITE=1 cargo test --quiet --manifest-path engine/Cargo.toml \
  --test forecast_eval -- --nocapture
