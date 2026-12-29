# Finish a weekly or monthly session in Cashcast

Use this for results 5 and 7 of every guided session, including month-end,
scheduled runs and retries. Keep `CASHCAST_GUIDED_UI=1` set only for session
commands. Never create, open or share custom HTML, artifacts or standalone
files. Leave export settings alone. A dry run changes nothing.

Check the forecast and import status first. Apply the five calendar days
rule in `investment-plan.md` before any investment check. Refresh account
evidence, quotes and FX. If a check fails, retain the hold, give a safe
action now and explain what evidence would change it. Recheck after corrections.

## Reconcile and recommend

Use steps 2–5 only for an enabled investment review. Always check payments,
show available strategy guidance and explain any missing access.

1. Compare prior decisions in the private profile with permitted Cashcast
   output. Never open private out, inbox, downloads, data or docs.
   Use the earlier plan for continuity only. Check the dates on bank balances,
   bills, payroll, orders and settlements against fresh evidence. Explain
   differences between the ledger and the provider. Give dated provider totals
   precedence. Exclude other owners, uncertain proceeds and missing cost records.
   Run the rent readiness check below before Apple previews and before listing open tasks.
2. Follow `investment-plan.md`. Recompute the reserve and low point using
   remaining flows only. Separate bank minimums from the combined target.
   Reprice all proposed switches and update investment gains, losses, exposure,
   contribution room, tax scenarios, household milestones and dated actions.
   Keep the original goal dates. Retire completed steps only with evidence.
   Carry unresolved items into the current plan with a safe action and date.
3. Run three sequential independent reviews of a sanitized proposal. First
   test cash and pending commitments. Then compare concentration, overlap
   and the alternatives to selling. Finally test tax, fees, timing and clarity.
   Revise after each round. Record the result and change in the Sunday review.
   If a reviewer is unavailable, say so and retain the affected hold.
4. Update approved planning text in the active private profile. Replace
   `weekly_hold` entries with the remaining dated discrepancies and reasons.
   Include any failed weekly checks even when the standalone command succeeds.
   Clear only resolved holds. An unresolved hold means no optional allocation.
   Keep the existing calendar with action, why and a conditional Plan B.
5. Set `actions_as_of` to today's local ISO date. Replace `weekly_actions`
   with three short rows in decision order. Give each a `when`, `action`,
   `why` and `plan_b`. Start each action with a verb and a specific amount
   or limit. Include today's recommendation, next funding priority and the
   investment decision with the next check. Explain the risk of a delay.
   Name a trigger and an alternative in each Plan B. Keep each sentence short.
   No stale instructions, raw rows, duplicate payments or automatic trades.
6. Lead with **Pay or transfer now**. Replace `payment_decisions` under
   `[investment_strategy]` with one row per card and transfer route, including holds.
   For each card, match `card_id` to the wallet. Record the verified
   `statement_remaining_cents` after posted payments, ISO `statement_due`
   and `autopay` (on, off or unknown). Omit unverified amounts or dates.
   Show every card on each review. Record signed `posted_balance_cents`
   (credit negative) as a reference only. After checking all routes, set
   `scheduled_checked` and `scheduled_cents` for confirmed upcoming coverage.
   A verified zero is distinct from missing data. Exclude posted payments
   from the scheduled amount. The manual shortfall is the unpaid statement
   less upcoming coverage. Show any optional extra against the posted
   balance after full statement coverage. Explain unknowns. A calculation
   alone never authorizes sending money. A dated reference may show the
   estimated balance if the bill clears. Never use it for an instruction.
   Never infer a due date from a closing date. Autopay alone does not
   prove a debit. Keep the optional target at close separate from the bill.
   An account group can include separate transfers. Verify the amount,
   date and counterparty of each entry before linking anything.
   Use a unique, stable `subject`, the source date `as_of`, factual `evidence`,
   `status` and a short `next` step. Apply the bank-balances action list.
   Use Check or Hold with `review_on` today for older evidence. Keep the real
   source date. Name the remaining bill, issuer deadline, autopay and next check.
   Only use Pay or Transfer for a verified manual action today. Include
   positive integer `amount_cents`, `currency`, `source`, ISO `due` and true
   `scheduled_checked` and `funding_checked` after reconciling both.
   Use Covered or No action only with fresh proof. Use no payment instructions
   in the other notes or proposed actions. Keep scenarios separate.
   Resolve Check and Hold automatically using approved records and current provider
   reads. Never ask the owner to look up or enter bank facts. If proof is
   missing, keep the hold. Record dated evidence in `evidence`. In `next`,
   name the next automatic check and deadline. Never put a payment instruction
   in either field. Distinguish a rent charge posting from a scheduled payment
   and a transfer sent from cleared cash. Match each event to its own source.
   A charge posting never proves the card was paid.
   Prepare local previews without asking which apps to include. Run
   `bin/cashcast reminders preview` and `bin/cashcast calendar preview`.
   Explain the proposed tasks and dates. Sync needs separate approval.
   Get explicit approval in chat before writing to either app.
   Apple approval excludes Notion. Run only the approved commands,
   `bin/cashcast reminders sync` and `bin/cashcast calendar sync`.
   Check both current receipts in the weekly result. A preview cannot
   resolve a failed write or a held removal.

## Rent readiness

In weekly, monthly and task reviews, run `bin/cashcast tasks list --json`.
For each due `rent-ready-YYYY-MM-DD` in the agent lane, use its exact ID
and the owner's rule. Check the funding and payment method automatically.
A full posted charge on the expected card for this rent cycle settles
readiness. Match the biller, currency, amount including fees and charge
window to the current schedule. Advance charges can cover next month's rent.
Do not ask the owner to confirm a match again.

An earlier credit, a pending authorization or a balance alone cannot prove
posting. For a pending charge, close readiness only if the owner's rule
allows it and both funding and payment method checks pass independently.
Leave short, disputed, reversed, duplicate or ambiguous charges open
for automatic recheck.

Outside dry runs, set `id` to the verified occurrence and run
`bin/cashcast tasks verdict "$id" pass --reason "Rent readiness verified for this cycle"`.
Append `--source browser` for a site check. Re-read the list. Verify the old
ID is gone and the next occurrence remains scheduled. Never advance a future
task. Refresh the session and previews after a change. Keep charge posting,
card repayment and landlord receipt independent. Only the landlord's own
evidence can settle a receipt check. Apple writes still require approval.

## Verify the Cashcast UI and give the owner the next actions

1. Update the current `[[weekly_notes]]` in the private profile in place
   (see `profile/profile.example.toml`). Keep one decision per item. Use
   `checked` for review results, including month-end checks, and `asks` for
   remaining owner steps. Remove resolved asks and outdated actions.
   Keep numbers and transaction details out of notes. Do not enable a
   disabled investment review or change a setting without explicit approval.
2. Validate with `bin/cashcast config`. Recheck `bin/cashcast weekly --status`
   and the consent-gated forecast, tasks and strategy after the final edit.
   Check the current review date and selected person. Never promote a preview,
   a prior week, a failed refresh or an incomplete import to a current result.
3. Reuse the signed-in Cashcast tab from before the attended batch.
   The Orca launch command `bin/cashcast web --open-weekly-orca` belongs
   only to initial setup when no tab is open. Refresh the same views.
   In Weekly and Monthly review, verify exactly one loading state in the
   active timeline row. Keep unfinished rows unclickable until complete.
   Never repeat the loader in the header or footer or in separate blocks.
   Show no stale data or incomplete payment instructions. Never put a
   private URL or token in chat.
   If the app fails, repair and retry it. Name any unresolved failure and
   give verified instructions in chat without creating a replacement page.
4. Show **Weekly report** (`#/weekly`) and **Forecast** (`#/forecast`).
   Compare cash, net worth and monthly investment amounts in one chart.
   Plan ahead (`#/forecast?section=plan`) shows temporary scenarios.
   Show **Investment strategy** in Forecast (`#/forecast?section=strategy`,
   formerly `#/strategy`). Find Holdings under Records.
   Check current actions and dates against tasks,
   payment coverage and the final category review. Explain the next three
   month ends, the cash low and its date, the floor and any shortfall. Show
   the investment decision, reserve, risk, next trigger and Plan B. For any
   withheld or disabled result, state its status and how to unlock it. Keep
   optional moves on hold when evidence is missing.
5. In the app and in a short chat recap, lead with **Today** and **Rest of
   this week** in date order. For each verified manual payment or transfer,
   give the owner the source, destination, amount, currency, deadline, reason
   and how to check completion. Show funding before payment. Exclude covered
   bills and unverified scenarios from instructions. If no move is safe or
   due, say so and give a specific check or the next review date. Never move
   money. Include the forecast and investment decision in the recap.
