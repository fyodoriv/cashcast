# 14. The net total is the main number, and boundaries can refuse any option

- **Status**: accepted
- **Date**: 2026-11-01

## Context

The owner asked for one main metric: their net total, everything they have
minus everything they owe. Higher is better. Each section already found gains
(cash back, fees, tax, invested cash), but nothing compared them on one scale,
and nothing stopped a section from proposing a move the owner would never
make, such as more work hours or selling the home.

## Decision

- `cashcast-engine net-total` (engine/src/net_total.rs, decision 0010) sums
  one signed CAD value per source: bank accounts, card balances as debt, Wise
  in every currency, investments at market (at cost when no market value is
  recorded), crypto at the exchange price, and `[[net_total.items]]`. Python
  only gathers these aggregates, with group labels and never account names.
- Every account the owner holds counts once, in the right part (2026-12-06).
  Accounts classed `other` in `[accounts]` (hand-held cash, wallets, a savings
  account kept out of the forecast) count in Cash as "Wallets and other
  accounts", and stay out of the forecast's cash; one an API balance of the
  same service holds (Wise) counts once, from the API. A recorded broker
  savings or cash account outside a registered plan counts as cash, not as a
  "Non-registered" investment. A recorded balance for an account in
  `[moneywiz.not_tracked]` (someone else's money) adds nothing.
- Each run saves one point a day in `data/net-total-history.json`. The trend
  compares with the newest point at least 30 and 365 days old.
- Every section can offer options (`sec.data["net_options"]`); each has an
  effect a year on the net total. Before ranking, the engine checks each one
  against `[boundaries]` in `profile.toml`: work hours (no burnout), a cash
  floor with a margin (default 5 %, at most 20 %, like `[transfers] buffer`),
  risk, new debt, keeping the home, and refused tags. A refused option is
  never recommended. It still shows, with the reason and its effect, so the
  owner sees what each limit costs.
- Unknown work hours refuse any option that adds work. The safe default is
  "no".
- The net total leads the strategy document, `bin/cashcast` start output and
  the web app's home.

## Consequences

- An option ranks by its first-year effect (effect a year minus its one-time
  cost). Long-run compounding is not modelled; expected returns are the
  FP Canada projection assumptions, a planning number, not a promise.
- The investment recommender (`invest_plan`, decision 0013) offers each gain
  move as an option: the middle of its range a year, its known cost once.
  Its cash move replaces the net total's rough "invest cash above the floor".
- Money moves stay reminders; the net total never moves money.
- One source per account, one rule for whose money it is (2026-12-20). An
  account in `[moneywiz.not_tracked]` is someone else's money: the net total,
  the cash figure, the investments table and the five-day data check leave it
  out (`Situation::is_not_tracked`, `situation::is_left_out`). Precedence when
  two sources hold one account: a recorded card balance, then a recorded
  service balance (`api record`), then the summary (export) account. An
  `other` summary account whose name holds the service of a recorded cash or
  investment balance (a group pension) is skipped, so it counts once.
