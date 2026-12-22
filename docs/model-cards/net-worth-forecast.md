# Model card: net worth forecast

Status: in build. Every result below is `PENDING` until the synthetic eval
(`scripts/forecast-eval.sh`) reports it. Public numbers come only from that
synthetic set, never from a real person's data.

## Use

- **For**: one person in Canada who wants to see roughly where their net worth
  could be in each of the next months, and how much to invest each month.
- **Not for**: predicting markets, picking assets, tax filing, or any decision
  that needs a promise. The page says: "These are planning numbers, not
  predictions of the market."
- **Where**: the Forecast view (`Net worth by month`) and
  `bin/cashcast forecast --json-net-worth`.

## Data

- Start values: the same net total the app prints, part by part (cash,
  investments, crypto, debts). One cash definition ([decision 0020](../decisions/0020-one-cash-definition.md)).
- Cash by month: the existing cash forecast.
- Assumptions: `knowledge/data/invest_evidence.toml`. Each row has a value, a
  low and high, a source link, a date and a confidence (`verified`, `estimate`
  or `heuristic`). A user can override a row by `id`.
- Everything stays on the person's computer.

## Method

1. `net worth = cash + investments + crypto - debts`, to the cent.
2. Investing moves money from cash to investments. On its own it changes net
   worth by 0.
3. Investments grow monthly at `(1 + yearly)^(1/12) - 1`. Crypto growth is 0 %:
   there is no evidence for a number, and the page says so.
4. The 80 % range comes from a seeded simulation (10,000 paths, fixed seed).
   Cash misses are resampled from past backtest misses by months ahead. Returns
   are lognormal per bucket. The range is then scaled by a learned width.
5. A "do nothing" line shows the same months with no new investing.
6. The cash method may switch on its own only through a gate: at least 8 paired
   origins, month-end WAPE at least 1.0 point lower, monthly net WAPE not worse,
   the gain survives dropping the best origin, and no switch in the last 60 days.
   A promoted method that does worse for 3 months is rolled back.

## Results

| Check | Target | Result |
|---|---|---|
| 80 % range coverage, synthetic set | 75 % to 85 % | PENDING |
| Loop finds the planted better method | at least 80 % of worlds that have one | PENDING |
| Loop switches wrongly | at most 5 % of worlds that have none | PENDING |
| Months that break the net worth identity | 0 | PENDING |
| Loop WAPE against "never switch" | not above | PENDING |

## Limits

- Few past months: with fewer than 6 backtest origins there is no range, and
  the page says why. It never prints a range that was not computed.
- The simulation assumes returns are independent from month to month.
- Payroll contributions (group RRSP, employer match, share plan) are counted
  only when configured. Otherwise they are 0 and the forecast may be low.
- Debts are held flat: cards are paid in full and their spending is already in
  the cash forecast.
- Inflation is one number. Real net worth is a rough guide.

## What it never learns

Stock and crypto returns. A few months of prices say almost nothing about
long-run returns, so these come from sourced assumptions and stay there. Only
the cash method and the range width may change from the person's own history.

## Failure modes

| Failure | What the person sees |
|---|---|
| No net total | A banner says why. No chart or table. |
| Cash forecast blocked | A banner says why. |
| Too little history | "No range yet", with the number of past months. |
| Opening cash differs from the net total's cash | A warning, never hidden. |
| A new method looks good by luck | The gate keeps the old one and logs which condition failed. |
| A switched method then does worse | Rollback, stated in plain words on the page. |
| Market moves far outside the range | The miss table shows it, and the part that was wrong. |
