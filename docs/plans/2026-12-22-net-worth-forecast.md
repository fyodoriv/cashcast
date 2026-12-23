# Net worth forecast that learns from its own misses

Date: 2026-12-22. Status: in progress. Three lanes build it: the projection
(engine), the learning loop and the web page.

## Goal

`bin/cashcast forecast` and the web plan show, for every forecast month: cash,
what to invest, payroll contributions, growth, investments, crypto, debts, net
worth and an 80 % range. Every assumption is visible with its source and date.
The model scores its own past predictions and may improve, behind a gate.

## Pre-registration (written before any result)

- **Hypothesis**: a gated loop keeps the forecast at least as accurate as
  today's fixed method, and calibrated ranges hold the real value about 8 times
  in 10.
- **Measurement**: `bin/cashcast backtest` (policy line) on real data, run by
  the owner's lead agent. `scripts/forecast-eval.sh` on the public synthetic
  set, in CI.
- **Success**: loop month-end WAPE is not above "never switch" on real data
  (now 23.9 %). On synthetic data 80 % ranges cover 75 % to 85 %. The loop
  finds the planted better method in at least 80 % of worlds that have one. It
  switches wrongly in at most 5 % of worlds that have none. 0 months break the
  net worth identity.
- **Pivot**: if the loop is worse than "never switch" by 1 point or more, ship
  it as advice only (`mode` stays manual) and say so on the page.
- **Anchor**: Hyndman and Athanasopoulos, FPP3 5.5, 5.8, 5.10, 13.4; Gibbs and
  Candes 2021 (adaptive conformal inference).

## What a month shows (this lane: engine, `forecast/net_worth.rs`)

- `net_worth = cash + investments + crypto - debts`, exact to the cent.
- `investments(t) = investments(t-1) + to_invest(t) + payroll(t) + growth(t)`.
- Investing moves money; it adds 0 to net worth on its own. The forecast's
  `month_end` is already after `to_invest`, so it is never subtracted twice.
- Start values: the same net total the app prints, part by part. Cash rows
  come from the existing forecast. A gap between the two cash numbers shows as
  a warning.
- Debts: cards are paid in full each month, so the balance stays flat.
- Payroll contributions: configured, else 0 with a row that says the forecast
  may be low.
- Cash earns 0 % in the projection (a stated assumption, so the figure is not
  too rosy).
- Growth compounds monthly: `(1 + yearly)^(1/12) - 1`.

## Assumptions (shown, never hidden)

Values live in `knowledge/data/invest_evidence.toml`; a user overrides by `id`.
Stocks: `pag-equity` minus the fund fee. Bonds: `pag-fixed-income`. Crypto:
central growth 0 %, because there is no evidence for a number. New sourced
facts for volatility and correlation. Inflation gives net worth in today's
dollars. A "do nothing" line keeps new money as cash.

The forecast's own inputs are rows too: spending a month in the forecast (its
source is "your setting" or the method's name; the high end is your 12-month
average), the 12-month average, the average without one-time costs, pay per
cheque, cheques a year and extra income a year. A one-time cost is a category
month at least 8 times the category's usual month (16 times for travel and
tax) and at least $500. The costs left out are listed by label and month in
the private output only (`spendingLeftOut`, not saved in the snapshot). When
the spending setting is more than 10 % away from the 12-month average, the
plan warns, and `ifSpendingAsLastYear` gives net worth in the last month if
spending equalled that average (a full run with a flat baseline set to it).
The default setting does not change: the owner chooses.

## The range

Seeded Monte Carlo (fixed seed, 10,000 paths, no clock, no global state): cash
misses resampled from the backtest's own misses by months ahead, plus
lognormal returns per bucket. The 10th and 90th percentiles are the range,
scaled by `interval_scale` from the registry (1.0 when absent). Fewer than 6
backtest origins: no range, and the output says why.

## Tests (this lane)

1. The identity holds on every month.
2. Investing changes net worth by 0 on its day.
3. Same input gives the same bytes.
4. Missing net total gives status `no-net-total`.
5. Missing payroll gives 0 and a visible assumption.
6. Fewer than 6 origins gives no range.
7. Output without consent is withheld.
8. A canary string never reaches any output.

## Done check

`scripts/check.sh` green; the success line above is reported as measured, a
miss included.
