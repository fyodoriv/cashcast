# Vision

Keep this to one screen. A PR is accepted or rejected by reading only this page.

## Problem

People in Canada with several banks, cards and brokers leave money on the
table every month. They use the wrong card for a category, miss a cap reset,
pay a bank fee, let a card report high utilization before a mortgage, or keep
too much cash idle. The tools that would catch this either need your bank
logins in someone's cloud (aggregators) or are generic spreadsheets with no
Canadian rules. This tool keeps the data on your computer and knows the
Canadian rules.

## User

A person in Canada (any province or territory) who runs a coding agent and
wants their finances optimized with five minutes a month. One copy can serve
a household: each person has their own private folder.

## Success

- **North star**: the person's **net total**, everything they have minus
  everything they owe, in CAD. Higher is better. Every section offers options
  and the strategy ranks them by their effect on the net total, inside the
  limits the person sets (`[boundaries]`: no burnout, a cash floor with a
  margin, risk, debt, keeping the home). A move that breaks a limit is never
  recommended; it shows as refused, with the reason. Measured by
  `bin/cashcast net-total` (trend over 30 and 365 days,
  `data/net-total-history.json`; [decision 0014](decisions/0014-net-total-north-star.md)).
- **Metric**: net yearly gain the strategy finds versus the person's current
  routine: cash back net of fees, fees avoided and tax saved. Pre-registered
  for the owner: **at least +$800 a year**. That is the gain the hand-made
  hand-made plan found when it moved from 3 cards to 4.
- **Target**: monthly review done in at most 5 minutes; zero private-data
  leaks (canary tests green); forecast verified to the cent.
- **Measured by**: `bin/cashcast strategy` (the cash back "Net" line and the
  alternatives total), the review's time from `review_shown` to
  `reminders_sync` in `logs/events.jsonl`, and `scripts/check.sh`.

## The floor, always first

Correct money numbers come first: a wrong sum is worse than no AI. State on
2026-12-22 (task ids are in [GitHub Issues](https://github.com/fyodoriv/cashcast/issues)):

| Kind | Must hold | Check | State |
|---|---|---|---|
| blocks | Private data stays private and is not left behind on disk | `scripts/public-readiness.sh` and `scripts/e2e.sh us-06` | not met: `remove-leftover-temp-copies`. The public check passed today |
| blocks | The gate on `main` is green | `gh run list --branch main --limit 1` | holds: last finished run passed (`dd287b92`) |
| blocks | No money number a user sees today is known to be wrong | `bin/cashcast forecast`, `bin/cashcast moneywiz diagnose`, `bin/cashcast doctor` | not met: `forecast-spending-double-count`, `fixes-regress-investment-cash`, `tax-bpa-phase-down` |
| watched | Every inbox file is read, or named as a gap with its cause | `bin/cashcast columns` | not met: `inbox-files-not-read` |
| watched | The forecast follows a spending level that moved | `bin/cashcast forecast`, its accuracy line | not met: `forecast-level-shift` |

The AI track waits only for the rows marked blocks; watched rows go first in the
task queue but do not block it.

## The AI quality track, next in line

People can only trust AI output that is measured. cashcast proves one AI part:
a local model sorting the bank rows that the category rules miss, compared with
the rules alone on right answers, wrong answers, time and cost. When the blocking
rows hold, this track comes before every other improvement. Measuring the rules
changes no product behaviour, so it may run beside floor work.

- **Number**: share of made-up, held-out bank rows sorted into the right
  category (with the share sorted wrong beside it).
- **Baseline**: rules alone, 63 % right and 32 % wrong on 44 held-out rows
  (2026-12-22). An agent wrote the rows and no person has checked them yet. For 3 of the 44 rows
  (moves between accounts, 5 more in `dev`) no pick counts as right.
- **Target**: by 2027-03-31, at least 15 points above the rules alone, with
  wrong answers up by at most 10 points, on this computer at no cost per run.
- **Stop**: a gain under 5 points, model answers right less than 60 % of the
  time, or over 5 seconds a row. Then the rules stay, and the result is written down.

Work that serves neither the floor nor this track waits.

## Non-goals

- No cloud storage, no hosted service, no bank-login aggregation.
- No agent ever moves money, trades, or pays. Those become reminders.
- No personal "buy this stock" calls and no forecasts stated as facts. The
  tool gives screens, rules and arithmetic; investment moves show a gain
  range with evidence, rank "do nothing" beside them and respect the owner's
  overrides (decision 0013). It is not a licensed advisor.
- No support outside Canada (tax, accounts and card rules are Canadian). One exception: `jobs compare` estimates a job in another city, US tax included.
- No Musk-affiliated services or APIs.

## Kill criteria

Stop or archive the project when any of these holds:

- Through 2027-06-30, the strategy finds under $200 a year of net gain for the
  owner across three monthly reviews in a row. The hand-made plan is then enough.
- A private-data leak reaches git or a third party and the fix needs more
  than a test and a patch, so the privacy model is unsound.
- The owner skips the monthly review four months in a row by 2027-06-30.

## Wrap, do not rebuild

We always wrap the best tool that fits us. For each job, name the tool, hand
the job to it, and add only what it lacks: the Canadian strategy layer. The
Prior art table names each choice. Re-check every choice each quarter, and
when a stronger tool appears. When a better tool fits, switch to it and delete
our copy. Code that does a wrapped tool's job again is a defect.

## Prior art

| Tool | Overlap | Verdict (wrap, contribute, or build only the gap) |
|---|---|---|
| Monarch, Copilot, YNAB | budgets, categories, net worth | wrap as **inputs** (CSV exports); they are cloud-hosted and have no Canadian card-routing or tax logic |
| MoneyWiz | local budgeting with bank sync | wrap as the ledger the owner keeps: read its database, add bank rows through its URL scheme (decision 0006) |
| Wealthsimple Tax and other NETFILE software | filing | wrap for filing; this tool only estimates rates for decisions |
| Koinly, ZenLedger | crypto cost basis | cloud-hosted, so `holdings` keeps a local ACB; switch to a local tool that fits |
| Credit-card comparison sites (e.g. MoneySense, Ratehub) | card catalogs | cite as sources in `knowledge/`; they do not optimize your own wallet against your caps |
| Actual Budget (open source, local) | local budgeting | closest local tool; no Canadian strategy layer. Wrap its exports; build only the strategy layer here |
