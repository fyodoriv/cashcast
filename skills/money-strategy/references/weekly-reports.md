# Finish the two weekly reports together

Use this for result 5 and result 7 of every guided weekly, including the
last Sunday and any retry. Run after the final data corrections. A dry run
never publishes. Keep the schedule, consent and transfer rules unchanged.

Start with the five calendar days rule in investment-plan.md. Obtain fresh
account_checks, quotes and FX before drafting either page. Replace stale
numbers in the calendar and cards. Publish the hold and next retry on both
pages if evidence stays incomplete. Repeat this after any correction.

## Reconcile and recommend

1. Read the prior Sunday page at the existing local destination and the
   permitted `invest-plan` output. Never open private out, inbox, data or docs.
   Use the earlier plan for continuity only. Check the dates on bank balances,
   bills, payroll, orders and settlements against fresh evidence. Explain
   differences between the ledger and the provider. Give dated provider totals
   precedence. Exclude other owners, uncertain proceeds and missing cost records.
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
4. Update the active private profile in place. Preserve `sunday_file`. Replace
   `weekly_hold` entries with the remaining dated discrepancies and reasons.
   Include any failed weekly checks even when the standalone command succeeds.
   Clear only resolved holds. An unresolved hold means no optional allocation.
   Keep the existing calendar with action, why and a conditional Plan B.
5. Set `actions_as_of` to today's local ISO date. Replace `weekly_actions`
   with three short rows in decision order. Give each a `when`, `action`,
   `why` and `plan_b`. Start each action with a verb and a specific amount
   or limit. Include today's recommendation, next funding priority and the
   investment decision with the next check. Explain the consequence of waiting.
   Name a trigger and an alternative in each Plan B. Keep each sentence short.
   No stale instructions, raw rows, duplicate payments or automatic trades.

6. Lead with **Pay or transfer now**. Replace `payment_decisions` under
   `[investment_strategy]` with one row per card and transfer route, including holds.
   Use a unique, stable `subject`, the source date `as_of`, factual `evidence`,
   `status` and a short `next` step. Apply the bank-balances action list.
   Use Check or Hold with `review_on` today for older evidence. Keep the real
   source date. Name the remaining bill, issuer deadline, autopay and next check.
   Only use Pay or Transfer for a verified manual action today. Include
   positive integer `amount_cents`, `currency`, `source`, ISO `due` and true
   `scheduled_checked` and `funding_checked` after reconciling both.
   Use Covered or No action only with fresh proof. Use no payment instructions
   in the other notes or proposed actions. Keep scenarios separate.

## The Weekly and Strategy views

The local web app shows both reports from the engine: `#/weekly` and
`#/strategy` of `bin/cashcast web`. Write this week's text under
`[[weekly_notes]]` in the private profile (see `profile/profile.example.toml`)
and keep `weekly_actions`, `weekly_hold` and `calendar` as above. Never paste
numbers into the notes. The view reads them from the engine.
`bin/cashcast weekly --status` prints the sync status the view shows first.
While `weekly.standalone_file` is on (it is off by default), also publish the standalone page below.
When it is off, the command prints "Sunday page not written" and the steps
below about the standalone file do not apply.

## Publish in place

Only for an enabled personal investment review. For a standalone question, leave the Sunday page alone.
Use the default user's existing `sunday_file` basename in the local reports
folder even if it contains a date. Other users keep their own folder.
Always show the actual date in the page. Never generate a fresh filename.

Write the complete current seven-result Sunday HTML as input to the command
below. Keep the existing sections and local links up to date, including
category review, outstanding tasks, payments, forecast, investment decision
and blockers. Put monthly close results in the same page when due. Include
the three markers exactly once. Substitute today's ISO date. Keep the two
slots outside details and above diagnostics. Do not copy a previous card
grid or strategy links into the draft. Cashcast supplies them.

~~~html
<!--cashcast-review YYYY-MM-DD-->
<!--cashcast-actions-->
<!--cashcast-strategy-->
~~~

Place the actions just below the short page heading. Put the strategy link
in the visible investment section. Use a self-contained page with a viewport
and local styles. Put the review marker in the head. Cashcast inserts the
system palette there. Use the variables from `web/src/palette.css` for all
colors. Keep the reasons visible on a phone without opening proof.

Validate with `bin/cashcast config`. Pipe the full page on stdin to
`CASHCAST_PUBLISH_SUNDAY=1 bin/cashcast invest-plan` using a quoted heredoc
so dollar amounts stay intact. For an installed report runner use its
equivalent command. Do not save a second HTML draft. Never publish a preview.

Require both “Sunday report updated” and “Saved” for the expected paths.
Verify the CLI strategy contains this week's decisions before its save line.
Inspect the Sunday page with details closed. Require the same dated priorities
and working local links to the original HTML and Markdown. Confirm any prior
payments, estimates and expired actions are gone. Compare the forecast opening
balance with the live total. Remove obsolete low points and buy dates. Check
the navigation and checklist against the final category counts. Remove asks
for work already verified. If a write fails, disclose
which report is stale, repair the inputs and retry the same destinations.
Only then share the two local links. Never post the private pages online.
