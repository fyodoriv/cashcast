# 20. One definition of cash, one cash floor, no food budgets

- **Status**: accepted

## Context

Three numbers all said "cash" and differed on one day: the Net total's Cash
(bank accounts, wallets, foreign balances and API cash), the reserve's "cash
now" (bank accounts and API cash only) and the forecast's opening cash (bank
accounts only, no conversion, not-tracked accounts included). Two numbers
also said "floor": the forecast's cash floor (the `[floor]` tables) and the
reserve's "invest above" line (three months of spending plus one month of
float). Home said "can invest above your cash floor" while Cash and investing
said "keep building cash first".

The owner asked for one definition, no food budget, and one floor that fits
a job change in 2027.

## Decision

- **Cash** is every account the owner can spend from within days, in CAD at
  today's rate: bank accounts (chequing and savings), cash wallets,
  foreign-currency balances, and the cash a service API reports. It is not an
  investment, not crypto and not money held for someone else
  (`[moneywiz.not_tracked]`). Card debt is shown apart, as debt.
- One function builds it: `strategy::cash::position`. The Net total builds
  its cash lines in the same pass, so its Cash row, the reserve check, the
  investing gate, the forecast's opening cash (`cash::apply_opening`, used by
  `bin/cashcast forecast` and the strategy) and the web headline
  (`headline.cash`) show the same number on the same day.
- One function decides each account's balance (`accounts::balance`). The
  newest dated reading wins: a `[balances]` value typed as
  `"AMOUNT@YYYY-MM-DD"`, or the bank file's balance. A plain typed number has
  no date. It applies, the report names the account, and the cash line says
  "date unknown". A bank value is current to its last row. A typed date that
  is in the future or cannot be read loses to the bank file, with a warning.
- Each view that shows cash also shows the day of its oldest balance. A stale
  wallet makes that date old on purpose: the reading is only as fresh as its
  oldest line.
- A deliberate subset gets another word. "Opening cash" is the cash at the
  start of the forecast, "month-end cash" is the forecast's later months,
  "Bank accounts" is the bank part of the Net total.
- **One floor.** `model::configured_floor` reads the owner's `[floor]` tables
  (else `[forecast] floor`). The forecast keeps that amount, and the reserve's
  "invest above" line, the investing gate and the Net total's cash boundary
  all read the same amount. The old formula (months of spending plus a month
  of float) is the fallback only when no floor is set.
- **One investing gate.** The floor alone does not allow investing. The gate
  is the floor, or `[boundaries] min_cash` when that is higher, plus the
  `[boundaries] margin`
  (default 5 %). `net_total::gate` computes it. The reserve section, the
  forecast's "To invest", the investment plan, the weekly review, the web
  headline and the Net total's cash boundary all use it.
- **No food budgets.** Budget proposals (the strategy `budget` section and
  `moneywiz budgets`) leave out any top-level category that names food,
  dining, groceries, restaurants or eating out
  (`budget_rules::FOOD_BUDGET_WORDS`). Spending reports still show food
  spending.
- **Two investing facts, two labels.** "Can invest today" is the cash above
  the gate now, never more than the forecast allows this month. "Forecast to
  invest by MONTH" is the total over the forecast and depends on the income
  arriving. The forecast, the invest plan, Home, Plan ahead and the weekly
  report use these labels. Charts draw and name one line: the floor plus
  margin.
- **A bank tier that counts all assets is not a chequing minimum.** The
  catalog marks it `waive_counts = "assets"`; only the owner's `keep` stays in
  chequing, and the rule shows as a note.
- An overdraft on a `never` account does not raise what can be invested.

## Consequences

- Wallets and foreign balances now count in the forecast's opening cash and
  the reserve check, so both can read higher than before. A wallet read long
  ago shows in the as-of date and the Net total's stale list.
- An account that is not cash but is classed `other` (for example a group
  pension) is counted as cash until the owner classes it `excluded` or lists it
  in `[moneywiz.not_tracked]`.
- The savings-account work adds savings accounts through the same function
  (they are class `cash`), so they join the number everywhere at once.
- Enforced by the test `every_view_shows_the_same_cash_with_its_date`.
