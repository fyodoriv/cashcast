# Net worth forecast: does the learning loop help?

This is the run after a bug fix (the first run is kept at the end). The bug: a combined method (mean or median of methods) added a negative candidate when the flat baseline was 0. The seed and the targets did not change.

Synthetic households only, seeded (20261222), 20 per kind, 48 months each.
Decision 0023 fixed the thresholds before this ran. Nothing here was tuned to pass.

The loop replays itself origin by origin: each pick uses only earlier months, then is scored on the next ones.
WAPE is the summed miss over the summed real month-end cash (lower is better).

| World | Households | Loop WAPE | Never switch | Naive (same month last year) | Switched at least once | Ended on planted method |
|---|---|---|---|---|---|---|
| steady | 20 | 0.5 % | 0.5 % | 0.7 % | 0 | n/a |
| seasonal | 20 | 0.6 % | 6.3 % | 0.6 % | 20 | 20 of 20 |
| level shift | 20 | 4.4 % | 4.4 % | 6.6 % | 0 | n/a |
| lumpy | 20 | 16.2 % | 15.5 % | 17.9 % | 13 | 0 of 20 |
| noisy | 20 | 3.8 % | 3.7 % | 4.5 % | 2 | n/a |
| no method is better | 20 | 1.5 % | 1.5 % | 1.8 % | 0 | n/a |

Where each world's loop ended:

- steady: trailing-12 average x20
- seasonal: same month last year x20
- level shift: trailing-12 average x20
- lumpy: trailing-12 average x18, mean of methods x2
- noisy: trailing-12 average x20
- no method is better: trailing-12 average x20

All worlds: loop 4.5 %, never switch 5.3 %, naive 5.3 %.

| Success line (decision 0023) | Result | Result line |
|---|---|---|
| 80 % ranges cover 75 % to 85 % of real month-end cash (out of sample) | 80.6 % (15085 of 18720) | pass |
| the loop ends on the planted better method in at least 80 % of worlds that have one | 50.0 % (20 of 40) | FAIL (known miss, reported as it is) |
| known miss (task forecast-learn-accuracy-eval): that line may not fall below its recorded 50 % | 50.0 % (20 of 40) | pass |
| the loop switches in at most 5 % of worlds that have none | 2.5 % (2 of 80) | pass |
| the loop is not worse than never switching by 1 point or more (all worlds) | 4.5 % against 5.3 % | pass |

Right switches: 20 of 40. Wrong switches: 2 of 80.

Line 2 failed: 50.0 % (20 of 40), target 80 %. It is a known miss (task forecast-learn-accuracy-eval); the cause and the next test are in decision 0023.

## First run, before the bug fix (same seed, same targets)

| World | Loop WAPE | Never switch | Naive | Switched at least once | Ended on planted method |
|---|---|---|---|---|---|
| steady | 0.5 % | 0.5 % | 0.7 % | 0 | n/a |
| seasonal | 0.6 % | 6.3 % | 0.6 % | 20 | 20 of 20 |
| level shift | 4.4 % | 4.4 % | 6.6 % | 0 | n/a |
| lumpy | 16.6 % | 15.5 % | 17.9 % | 11 | 0 of 20 |
| noisy | 3.8 % | 3.7 % | 4.5 % | 3 | n/a |
| no method is better | 1.5 % | 1.5 % | 1.8 % | 0 | n/a |

All worlds: loop 4.6 %, never switch 5.3 %, naive 5.3 %. Range coverage 80.5 % (15075 of 18720). Line 2: 50.0 % (20 of 40), failed. Wrong switches: 3 of 80 (3.8 %). Lumpy worlds ended on trailing-12 average x19, median of methods x1.

The net worth identity (every month: net worth = cash + investments + crypto - debts) is tested with the net worth model, not here.
