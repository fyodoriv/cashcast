# Case study: a forecast that learns from its own misses

Written for an AI engineering reader. Results are `PENDING` until the synthetic
eval reports them. Public numbers come only from the synthetic set.

## Problem

A personal finance app forecast cash. The owner asked for net worth by month,
the amount to invest each month, visible assumptions, and a model that improves
from its own predictions. The risk: a model that "improves" by fitting noise
looks better and gets worse.

## Constraint

One person has about 11 backtest origins. That is far too little to trust any
single comparison, and far too little to learn market returns. So the design
had to decide what may be learned at all.

## Design

- **Learn little, on purpose.** Only the cash method and the range width may
  change. Stock and crypto returns come from sourced, dated assumptions.
- **Save every prediction.** Each run stores the champion's and every
  challenger's prediction, never edited later. Each import scores the ones that
  matured, split by part (cash, investments, crypto, debts), so a miss says
  whether spending, pay or the market was wrong.
- **Forecast combination.** The candidates include a mean and a median of all
  methods, plus a seasonal-naive baseline ([Hyndman and Athanasopoulos, FPP3](https://otexts.com/fpp3/)).
- **Calibrated range.** A seeded simulation gives the 80 % band. Its width is
  adjusted by conformal methods (Gibbs and Candes 2021).
- **A gate, not a leaderboard.** A challenger needs 8 paired origins, a 1.0 point
  gain, no loss on monthly net, a gain that survives removing its best origin,
  and 60 days since the last switch. A promoted method that does worse for 3
  months is rolled back.
- **Honest page.** The page shows the method in use, the last decision and why,
  past predictions against what happened, and how often the range held.

## How it is evaluated

- **Nested rolling origin.** At each origin the gate picks using only earlier
  origins and is scored on the next months. That policy score is the headline,
  beside "never switch" and "naive". The in-sample best method is not.
- **Synthetic worlds** with a planted better method and worlds with none, so
  both missed switches and wrong switches are counted.
- **Pre-registered** thresholds: ranges cover 75 % to 85 %; the loop finds the
  planted method in at least 80 % of worlds that have one; it switches wrongly
  in at most 5 % of worlds that have none; 0 months break the net worth identity.
- **Pivot rule:** if the loop is worse than "never switch" by 1 point or more,
  it ships as advice only.

| Result | Value |
|---|---|
| Range coverage (synthetic) | PENDING |
| Planted method found | PENDING |
| Wrong switches | PENDING |
| Loop against "never switch" | PENDING |

## What failed

PENDING until results exist. The first failures to record: any threshold above
that is missed, and any condition of the gate that never held on the synthetic
set. A miss that is written down is a result.

## What I would take from it

With 11 origins, the strongest design choice was to refuse to learn most things.
The gate and the nested test cost more than the model, and they are what makes
the result believable.
