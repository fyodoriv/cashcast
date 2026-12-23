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
| No note, no row in the last 180 days, and a balance of 0 | explained | an old account, its past rows stay counted |
| No note, no row in the last 180 days, but a balance | held | old account that still has a balance |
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
| 3 | The text does not read like a transfer | the row text reads like a move between accounts |
| 4 | The text names a payee (generic bank words such as "interac", "transfer", "payment", "pymt", "tfr", "trf", "thank you" do not count; "auto", "point", "mobile" and "cash" stay in a name like "Mobile Klinik" but a text of only those names no payee) | the row text names no payee |
| 5 | No same amount in the same account within 3 days | possible duplicate |
| 6 | No opposite amount in another account within 5 days, whose size differs by at most 5.00 or 0.5 % (the larger): a transfer with a fee | possible own move |
| 7 | The payee has 3 or more other voting rows, and at least 4 in 5 are in this top-level category | new payee, few earlier rows, or often in another category |
| 7b | Or a yearly bill: in 2 or more earlier years, a voting row of the same payee and category within 31 days of the same day and between half and double the amount | (same reasons) |
| 7c | Or the row is under the stricter limits below, and the payee has 3 or more other voting rows in this category, or one of a similar size (half to double the amount) | (same reasons) |

Only a **voting** row counts as evidence for a payee: bank-backed, counted as
spending (so negative, not a transfer, loan, refund or a row in a
`not_tracked` account), not listed in another check group, not flagged by the outlier limits in the
same pass, and not worded like a transfer. Wrong rows never vouch for each
other. The one exception is the yearly-bill rule (7b): it also counts earlier
flagged large rows, because a yearly bill is an earlier large row.

Pass 1 to 7, 7b or 7c: the row is **explained** (group `outlier-explained`, no
question). A row the owner decided (`accepted_rows`) is never judged. A category
the owner set by hand is never changed: the rule does not write.

The payee key is the first two words of 3 or more letters, lowercase, numbers
dropped. Counts per reason (counts only, no names) print in
`moneywiz history --check` and ride in the JSON as `outlier_reasons` and
`off_net_worth_reasons`. In the rows JSON, a held outlier row carries its
reason in `why`, and each account in `off_net_worth_accounts` carries `reason`.

## Thresholds (proposed 2026-12-22, estimate)

The limits that **flag** a row never move: a month at 8 times the median
month, and a row over half of its category-year. A row they flag stays in the
list unless `judge()` explains it. The stricter limits are one more reason to
explain a bank-backed row (7c), never a way to hide it.

| Strict limit | Value | Evidence (synthetic) |
|---|---|---|
| Median month floor | a median under 100 reads as 100 | 8 months of 5, then one month of 700: flagged, and held for a new payee; explained for a payee with other rows here |
| Month multiple, travel and tax | 16 times | a trip month is big by nature |
| Row share of its year, travel and tax | over 3/4 | 70 % of the year in travel is flagged and held without evidence |

A row that both rules flag counts once, in the row group (`outlier-row`).

Real-data effect is unmeasured here: the owner runs `moneywiz history --check`
before and after. Pivot: if fewer than 20 % of the outlier rows settle, require
2 earlier rows instead of 3; if a settled row proves a duplicate, require a bank
row on the same day.

## Why a move is still open (the fix preview)

`moneywiz edit --fixes --dry-run` ends its refund lines with two counted
lists. They hold fixed sentences and counts, never a payee, an amount, a date
or an account name. The code is `engine/src/moneywiz_pair_reasons.rs`.

- **Own-move candidate pairs** (the pairs `moneywiz history --check` lists).
  Each pair is in exactly one reason, so the counts add up to the check's
  rows. A pair gets the first test it fails, in the order the rule runs them:
  two currencies, a barred account (gift, untracked, pension, plan), a row that
  is already a transfer leg, a row that is not plain, more than 3 days apart,
  no equal bank row, one equal bank row only (a click on the page, or no
  click), another fix already changes a row, the rule's own verdicts (a
  category you chose, income, a Return or Refund), two rows that could be the
  other half. A pair that fails none is "ready": the next fix run joins it.
  A pair in two currencies is judged by rule 2b (below) and gets its own
  reasons: no exchange rate for a currency on that day, converted sizes more
  than 3 % apart, then the same tests, with the bank row told by side ("on the
  withdrawal only" or "on the deposit only", with or without a click).
- **Outlier rows held as "reads like a move" or "possible own move"**. Each
  row gets one reason why no partner was found: an equal opposite row exists
  (then the pair's own reason), the other side is in an account with no bank
  export, the other side has a different amount (a fee or an edit), the other
  side is in another currency, or there is no opposite row within 5 days and
  the bank row carries a Transfer mark, the text matches an account of the
  owner, or the text names a person.

Nothing in these lists writes a row. A new rule needs these counts first.

## Moves in two currencies (rule 2b)

`moneywiz edit --fixes` joins a withdrawal in one currency and a deposit in
another when bank evidence proves one move. The code is
`engine/src/moneywiz_auto_fx_pairs.rs`, with one call from `main.rs`.

- **Same evidence as an own move in one currency.** A transfer mark or text on
  a side, an equal bank row on both rows, no shop, person, income or category
  you chose, no gift, untracked, pension or plan account, no other fix on a row.
- **The sizes agree.** Both rows are at most 3 days apart. Converted to the home
  currency at the day's rate, they are within 3 % of each other. Each row is
  the other's only candidate, both ways, and no equal row of the same currency
  competes. With no rate for a day, nothing is joined.
- **One judge, so the preview and the plan agree.** `Judge::reason` names the
  first test a pair fails. The rule joins a pair exactly when that reason is
  "ready", and the preview counts the same reason for every pair the check
  lists. A pair counted as joined is in `to_transfers`. Rows the check does not
  list stay silent.
- **When only a bank row or the transfer text is missing, you decide.** A pair
  that holds every other test, with an equal bank row on one row only or no
  transfer mark or text, is a one-click suggestion on the Fix categories page
  (`Judge::suggestion`, the same path as one-currency pairs). The click names
  the exact other row, and the writer then keeps both amounts. The 3 %, the
  one-candidate rule and the hand-category rule are never loosened: a click is
  your word, not a looser rule.
- **With one bank row, the text test that held it is named.** A person or shop
  is named, the deposit reads like income, or it reads like a refund. The
  preview and the page use the same words. With no click, the page shows that
  sentence under "Why cashcast did not settle it".
- **Your own move held by that text: pick the row by hand.** The row's "link"
  choice lists rows in another currency whose converted size fits within 3 %
  (up to 3 rows in all, 4 days). The pick goes through `transfer_join` and the
  copy test like any click.
- **The writer keeps both amounts.** Each side keeps its own day, payee, notes
  and ids. The withdrawal holds a sent, the deposit holds b received, and both
  legs hold the rate b / a and both currencies, as your own transfers do.
- **Checked on the copy.** `moneywiz verify-edits`, so also `edit --copy-only`,
  reads the raw columns back and names a column that is not as planned
  (`engine/src/moneywiz_fx_verify.rs`). Counts and column names only.
- **The probe cut by year.** `moneywiz probe --transfers` also prints the
  two-currency patterns per year of the withdrawal leg: a year, counts and
  patterns, no other date.

The live write stays with the owner. Run `moneywiz edit --fixes --dry-run`,
then `moneywiz edit --copy-only`, then the real run.
