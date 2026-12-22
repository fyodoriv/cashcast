# Outlier rows and accounts outside net worth

Answers: when does `moneywiz history --check` ask about a large row or an
account outside net worth, and when does it not?
Code: `engine/src/moneywiz_outliers.rs`, called from `check()` in
`engine/src/moneywiz_history.rs`. Tests: `engine/tests/moneywiz_outliers.rs`.

The check reads rows. It never writes. Only the MoneyWiz writer changes MoneyWiz.

## Two questions, two words

| Word | Question | Decided by |
|---|---|---|
| Net worth | What do I own? | MoneyWiz "Include in Net Worth" switch, per account |
| Earned and spent | What did money do? | Every counted row, whatever its account's switch says |

An old, unused account can sit outside net worth. Its past spending is real. It
stays in earned and spent.

## The two choices for an account (exact wording for the page)

| Page button | What it does | Config | Rows in earned and spent | Net worth and cash |
|---|---|---|---|---|
| **Stop asking** | Remember that you looked. The check stops asking about this account. | `[moneywiz.accepted_accounts]` | Still counted | Unchanged |
| **Remove from totals** | The account is not yours (someone else's money, a closed copy). | `[moneywiz.not_tracked]` | Removed | Removed |

`accepted_accounts` only silences the question. `not_tracked` changes the
numbers. The page must never call `accepted_accounts` "leave it out".
A third way is to count the account in net worth: a MoneyWiz change through
`moneywiz edit --accounts-file`.

Suggested button text: **"Stop asking, keep its rows"** and **"Remove from totals"**.
Suggested one-line help under them: "Stop asking: the rows stay in earned and
spent. Remove from totals: the rows disappear from earned and spent and from
net worth."

## Accounts outside net worth

Only a bank or card account is a question. A cash wallet, loan, investment or
asset account is expected outside net worth.

| Case | Status | Reason shown |
|---|---|---|
| `[moneywiz.out_of_scope]` reason starts with "not in use" or "closed", and no row in the last 180 days | explained | declared not in use: its past rows stay counted |
| No note, and no row in the last 180 days | explained | an old account, its past rows stay counted |
| Declared not in use, but a row in the last 180 days | held | declared not in use, yet it has a recent row |
| No such note, and a row in the last 180 days | held | rows in the last 180 days and no note that says it is not in use |

An `out_of_scope` reason about something else (for example "no export covers
it") is not a "not in use" note.

## Outlier rows

A row is an outlier when its month or its category-year is far above normal
(see the thresholds). Then `Evidence::judge` decides:

| Order | Check | If it fails: held, with this reason |
|---|---|---|
| 1 | Another check group already lists the row | another check already asks about this row |
| 2 | A bank file or statement backs the row | no bank row backs it: it is a hand entry |
| 3 | The row has payee text | the row has no payee text to compare |
| 4 | No same amount in the same account within 3 days | possible duplicate |
| 5 | No equal and opposite amount in another account within 5 days | possible own move |
| 6 | The payee has 3 or more other rows, and at least 4 in 5 are in this top-level category | new payee, few earlier rows, or often in another category |
| 6b | Or a yearly bill: in 2 or more earlier years, a row of the same payee and category within 31 days of the same day and between half and double the amount | (same reasons) |

Pass 1 to 6 or 6b: the row is **explained** (group `outlier-explained`, no
question). A row the owner decided (`accepted_rows`) is never judged. A category
the owner set by hand is never changed: the rule does not write.

The payee key is the first two words of 3 or more letters, lowercase, numbers
dropped. Counts per reason (counts only, no names) print in
`moneywiz history --check` and ride in the JSON as `outlier_reasons` and
`off_net_worth_reasons`. In the rows JSON, a held outlier row carries its
reason in `why`, and each account in `off_net_worth_accounts` carries `reason`.

## Thresholds (proposed 2026-12-22, estimate)

| Threshold | Before | Now | Evidence (synthetic) |
|---|---|---|---|
| Median month floor | none | a median under 100 reads as 100 | 8 months of 5, then one month of 700: flagged before (140 times the median), now needs 800 |
| Month multiple, travel and tax | 8 times | 16 times | a trip month is big by nature: 10 times the median flags in Fun, not in Travel |
| Row share of its year, travel and tax | over 1/2 | over 3/4 | 200 of 350 flags in Fun, not in Travel |
| Month multiple, other | 8 times | 8 times | unchanged: no knee in the real counts at 4, 6, 8, 12 |

Real-data effect is unmeasured here: the owner runs `moneywiz history --check`
before and after. Pivot: if fewer than 20 % of the outlier rows settle, require
2 earlier rows instead of 3; if a settled row proves a duplicate, require a bank
row on the same day.
