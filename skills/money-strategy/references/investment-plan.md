# Write a plan the owner can use

Use this for investment decisions, revisions and weekly result 5. A question
about one trade needs only the relevant checks. A full plan needs the sequence.

## Get current evidence before every investment check

Use at most five calendar days of age, inclusive, by the local review date.
Aim for today. Apply this to direct questions, holdings, prices, portfolio
comparisons, trade sizing and all weekly or monthly runs. Refresh before
giving advice, even if a saved report says everything passed.

1. Read each in-scope broker or wallet through an authorized connection.
   Obtain a current positions view with quantities, balances, available cash,
   unsettled funds, pending orders and contributions through the cutoff.
   Prefer a live view or dated positions export. Reconcile it to Cashcast
   after import. Retry missing data with the other authorized source.
   A new download, a recent trade, a login or another account at the same
   provider cannot prove the as-of date. A live current view can establish
   today's observation date unless it gives an earlier effective date.
   A Kraken account's pending-orders date also comes from `bin/cashcast api
   balances kraken`, which keeps the day and the count of open orders. The newer
   date wins. A count above 0 shows beside the date: check the order first. If two
   accounts have Kraken in their name, the API date is given to neither.

2. Replace account_checks in the private investment_strategy table. Use
   one entry per account, including zero balances, with the exact configured
   account label. Example with synthetic dates only
   `account_checks = [{account="Example", holdings_as_of="2026-11-12", balance_as_of="2026-11-12", orders_as_of="2026-11-12"}]`.
   Record a date only for verified, reconciled evidence. Leave missing fields
   blank. Never advance an old date to make a check pass.
   An account that can have no pending orders (a group pension plan) may
   carry `orders="not-applicable"` instead of `orders_as_of`. Only the owner
   sets it, only with that exact value, and the table then shows "not
   applicable". Holdings and balance dates stay required. Accounts in
   `[moneywiz.not_tracked]` or `exclude_accounts` are left out of the check.
3. Get each security price, fund NAV, crypto quote and applicable exchange
   rate with its own market date. Retry expired saved prices against the
   issuer or correct listing with permission. Never substitute a fill price.
   Check valuation currency, restrictions, fees and available proceeds.
   Reconcile balances, current contribution room and payroll against new
   activity. Keep historical trades, acquisition costs, prior performance
   and annual tax documents dated to their actual periods.
4. Run invest-plan. Read Five-day data check, Account evidence and market
   dates. Refresh and retry failures before the review. Treat missing, future
   or older dates as unavailable. List the affected account or symbol, date,
   reason and next retry. Exclude unverified numbers from current totals,
   gains, sizing and text, including old calendar examples and other tools'
   estimates. Preserve long-term targets. If any check fails, keep optional
   trades and deposits at zero in all views. Use verified
   balances only for essential bills. Show the oldest accepted date and
   coverage in Cashcast. Never turn a partial subtotal into a portfolio total.

## Identify the decision

Read the latest request, the active private profile and the consent-gated
`bin/cashcast invest-plan` output. This command can replace the enabled report.
Respect previews. Never run a live weekly session to answer a plan question.
Never open private inbox, data, docs or out files. If withheld, relay the exact
grant command and stop that part. Keep personal details local.

Write down in the report what the owner is deciding, what they need the money
for, when they might need it and what would change the answer. Separate stated
preferences from proposed limits. Willingness to sell says nothing about the
loss someone can afford. Preserve restrictions, exclusions and completed work.

If the owner says the plan is vague, repair the missing decision in the saved
plan. If they question a number, reconstruct it before rewriting. If they
question a recommendation, compare it with their alternative on identical
assumptions. Explain which evidence changed the conclusion or why it stands.
Never require a move ID for a question about the narrative.

## Reconcile only what could change the answer

- Use `bin/cashcast holdings` for inventory, `forecast` and `backtest` for
  timing, and `rrsp` and `strategy --section tax` for room and tax estimates.
  Match account owner, currency, dates and scope. Distinguish realized results,
  unrealized changes and deposits. Flag unpriced or shared assets. Never add
  a broker total to the underlying positions.
- For a disputed forecast, show opening cash plus remaining confirmed inflows
  less unpaid commitments. Reconcile any difference with the reported cash.
  Separate transfers, investment sweeps and spending. Check the lowest point
  before payday, first month above target and first month that stays above it.
  Recalculate without disputed receipts. If dates are missing, give a range
  and the next verification step. Keep unaffected work moving.
- Compare keeping holdings, using new savings, switching internally and selling
  to fund a different account. For each realistic option show the net amount,
  costs, liquidity lost, downside and time to recover. Use the same horizon.
  Verify current official rules and issuer cutoffs before relying on them.
  Treat room, contributions, deductions and estimated tax reduction separately.
  Check payroll, carryovers and the tax year across January. Never spend an
  expected refund or count one sale toward two goals.
- Reconcile each proposed change from current position to destination. Deduct
  existing holdings and pending buys from target purchases. Pending proceeds
  are unavailable. Check currency, costs, taxable gains, loss restrictions and
  plan limits. Distinguish a TFSA trade, withdrawal and later contribution.
  Check the combined exposure across accounts after the changes. Show remaining
  risk in dollars under a stated shock. If a sale is blocked, name what can
  still be done and the fact that would unblock it.
- Give settled proceeds and new savings separate review dates. At settlement,
  check the net proceeds and what to keep or reinvest inside that account.
  Settled TFSA cash is still inside the TFSA. Count it toward bank bills
  only after a confirmed withdrawal reaches the bank. When the reserve stays
  funded, reassess how much new income can go toward investing. A delay in
  one decision need not postpone the other.

## Put the decision before the evidence

Open with a recommendation, its size or safe limit, the strongest reason and
one reason to choose differently. A hold needs a useful action today.
Do the matching and calculations with the available evidence. Never leave
“check”, “compare” or “decide” as the owner's assignment. Recommend a default
even under uncertainty. Explain why it wins and name a concrete Plan B with
the observable trigger that would make it preferable. If records are missing,
state what Cashcast can verify next and what remains safe in the meantime.
For each step write complete sentences that answer these questions.

1. By which date or event should the owner act? Is it a review or a deadline?
2. What exactly changes, from which account to which destination, and why?
3. How much is available after other commitments? Give the calculation if a
   figure is missing. Label illustrative values and date any snapshot.
4. What could make this unsafe? What should the owner do instead, and when
   will Cashcast check the result?

For example, replace “Review investments in spring” with “On the April payday,
compare settled cash with bills through May. May falls below the reserve, so
keep the surplus accessible. Recheck in June after the final bill clears.”

For a full plan, cover this month, the next year and the owner's original
milestones. Show how to divide the next paycheque, what happens if income
disappoints and what counts as success. Put the current gap beside each goal.
Keep the detailed ledger below the decisions. Remove repeated advice and
explain any conflict with generic optimizer output.

## Make the change survive the next run

Use the existing private `[investment_strategy]` table and the schema in
`profile/profile.example.toml`. Update authorized planning prose in place.
Use `calendar_rule` for priorities and `calendar` entries with `by`, `title`
and `action` for dated decisions. Put the recommendation in `action`, the
reason in `why` and the trigger plus alternative in `plan_b`. Verify all three
in each current step after rendering. Reprice dated estimates on every guided
review. Update matching entries instead of appending duplicates. Keep missed
steps visible until reconciled. Set `done` only with evidence. Match each
holding to one restructure group. Keep recommendations separate from settings.
Ask before enabling a disabled report or changing targets, risk limits,
permissions or overrides. Never trade, transfer or sync reminders here.

After authorized edits validate with `bin/cashcast config`. Refresh with
`bin/cashcast invest-plan` and inspect only its permitted output. Verify the
decision and dates appear in the strategy **before the Saved line** if present.
Check the first action, its arithmetic and the fallback. Generic suggestions
after the save line cannot repair the report. During weekly and monthly
sessions follow [the Cashcast UI checks](weekly-reports.md).
Preserve weekly holds even when the standalone command lacks that context.
When provider records supersede the forecast, maintain dated `title` and
`text` entries in `weekly_hold` in the existing private strategy table.
Replace the same entries on retry. Clear them only once their discrepancies
are resolved and the forecast excludes already posted pay and payments.
If regeneration fails, report the stale output and resolve the error before
claiming success. A blocked or disabled report gets an explicit status.

For weekly reviews use the three existing judge rounds. In each round have
the reviewer try to identify the next action and a reason to reject it from
the sanitized draft alone. Revise anything they cannot reconstruct. Finish
with what changed, what stayed on hold, and the next dated check.
