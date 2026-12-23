# 12. A forecast model change ships only when it lowers the backtest miss

- **Status**: accepted (the rule "never switch settings automatically" is replaced by [decision 0023](0023-forecast-learns-with-a-gate.md))
- **Date**: 2026-11-01

## Context

The owner asked the forecast to learn from what went differently from the
last forecast. No earlier forecast had been saved, so there was nothing to
compare. A change that only looks better on the data it was fitted to can
make the real forecast worse.

## Decision

- Each `forecast` run saves its monthly lines in `data/forecasts/<date>.json`.
  `bin/cashcast backtest` scores the last saved forecast against the months
  imported since.
- `backtest` also forecasts from every past month with at least 12 months of
  history before it, using only that history (rolling origin, Hyndman and
  Athanasopoulos, FPP3 §5.10). It reports, per line, the mean absolute miss,
  the mean miss (sign) and the WAPE, and the misses by calendar month.
- A model change is pre-registered (metric, threshold, pivot) and ships only
  when it lowers the backtest miss on the same origins.

## Tried and rejected (2026-11-01, owner data, 18 to 24 origins)

- A spending method per category (trailing 12, 6 or 3 months, or the same
  month last year), picked by the backtest. Learned out of sample, it made
  the spending miss 30 % larger. Lumpy categories reward no short window.
- Taxes repeating the same calendar month on record when `[taxes]` is empty.
  The net cash flow miss grew 23 %: tax payments differ too much between years.

## Consequences

- The misses that remain come from flows the owner decides: large transfers,
  crypto sales, tax owing. They belong in `[taxes]` and `[extra_income]`, not
  in a history rule.
- `backtest.py` stays Python next to the model until `rust-3-forecast` ports
  `forecast/` as a whole (decision 0010).

## Test plan for recurring income (2026-12-14)

- **Hypothesis**. A fixed half-year pay rate can lag a sustained pay change.
  Test an optional forecast that uses the median observed pay per scheduled
  cheque over three complete months. Cap any change at 20% of the configured
  rate. Keep the existing category medians and never switch settings automatically.
- **Measurement**. Compare `bin/cashcast backtest` against trailing-12 median
  on the same rolling origins. Check net cash flow and cumulative month end.
  Run `cargo test --manifest-path engine/Cargo.toml --test forecast_model`
  for missing months, spikes and independence from future data.
- **Success**. Net cash flow WAPE falls by at least one percentage point,
  cumulative WAPE does not rise, and zero future months enter a forecast.
- **Pivot**. If either score misses the threshold, discard that candidate.
  Test a separate optional estimate of recurring unplanned income instead.
  Use the lower quartile of the last twelve monthly extra-income totals
  after subtracting known scheduled extras and flooring residuals at zero.
  Apply the same gates. If both fail, improve the method comparison to flag
  cumulative regressions and avoid recommending a switch on a tie.
- **Anchor**. Hyndman and Athanasopoulos, Forecasting: Principles and Practice,
  third edition, sections 5.4 and 5.10. Use rolling origins and robust estimates.

### Outcome

Neither candidate passed both gates on the same rolling origins. Recent pay
increased both errors. Recurring extras tied the active method. Both changes
were discarded. The backtest now compares cumulative and monthly error side
by side for each method. A visible monthly improvement is eligible only if
the unrounded cumulative error does not rise. No pay or spending rule changed.
