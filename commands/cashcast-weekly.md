---
description: Run the full weekly session, resolve open questions and show dated actions in Cashcast
allowed-tools: Bash(bin/cashcast:*)
---

Run the full interactive session in `.claude/skills/cashcast/SKILL.md` under
"Weekly session". Set `CASHCAST_GUIDED_UI=1` for all session commands. Use only
the Cashcast UI. Run independent checks in parallel and serialize shared writes.
Check bank facts automatically using approved evidence and current provider
reads. Never ask the owner to look up or enter balances, charges, payments or
transfer status. If proof is missing, retry the affected read, keep the hold
and continue through result 7. Ask only for required access, genuine owner
decisions and approvals. Verify each answer.
Use the session timeline for progress. Hide unfinished results and payment
instructions until verified. Run `bin/cashcast reminders preview` and
`bin/cashcast calendar preview` locally without asking which to prepare.
Show the proposed changes. External sync needs explicit approval in chat.

When the owner sets a 95% minimum, automatically resolve each supported decision
in the approved scope with documented confidence of at least 95%. Recheck the
evidence and verify before and after each change. Never assign a percentage
to “Sure”. Ask the remaining questions in Cashcast, one owner decision at a time.
Keep all consent, payment checks and write approvals in force.

Follow step 2d for each category in Fix categories (`#/fixcategories`).
Keep the purchase description and proposed label together on the owner's screen.
Use the matched merchant to identify the seller behind a processor. If one
biller covers multiple services, check authorized purchase history first.
Mark uncertainty. Never guess a transfer or silently change a category.
Only the owner approves logins, enters codes, grants consent or moves money.
Use Categories (`#/categories`) for shared names and missing categories.
Ask one question at a time. Show the branch, type and affected rows.
Keep the owner's draft. Preview is not a write. Apply only reviewed choices
with the backup and verify the result. Never ask for a file or a manual rename.

Apply every workflow correction to the source skill, test and sync it.
Show every card. Separate posted balance, unpaid statement, due date,
verified scheduled_cents, manual shortfall and optional extra after the bill.
Explain each unknown and withhold instructions when checks are incomplete.
Use card_id and today's verified statement_remaining_cents, statement_due
and autopay. Separate the bill from the optional target at close.
One account group can hold separate transfers. Never treat its net as a bill.
Show the matched bank description before asking about a transfer.
Recheck every open transfer. Test cards with
`bin/cashcast moneywiz edit --card-payments-only --copy-only` before approval.
A MoneyWiz link cannot prove the recipient.
Give one dated decision per account. Verify the sign and never pay a credit balance.

Give these 7 results in order:

1. **Real data from every bank today.** Check all active accounts, cards
   and investments per steps 0–1c. Skip monthly providers until due. Name
   missing evidence. With consent, use one attended batch for pending providers,
   e.g. `bin/cashcast fetch run td,cibc --headed`. For approved fallback see
   step 0b (`node fetchers/src/open-signins.ts --regular-chrome ID ...`).
   Send one sign-in prompt, check ready tabs and retry only failures.
   Continue with `weekly --after-fetch`.
2. **MoneyWiz matches the banks. Write it, do not ask.** This covers routine
   sync only. Follow steps 2b–2d for previews, category approvals and verification.
   Verify with the banks before you finish. Require 0 to add, "Last day off: none"
   and today's live balance for every account. Explain each exception.
3. **The fewest transfers, with easy-to-type amounts** between accounts.
   Use `bin/cashcast transfers --balance …` as a scenario. Follow
   `skills/bank-balances/SKILL.md` sections 2–4 for bills, targets and funding.
   Use only the live site balances read today, never a download's balance.
4. **Charges on the wrong card**: `bin/cashcast cards missed` (totals per card and category, never one
   charge), plus the 30-day view (`--since`), so the owner learns which card to use.
5. **Forecast and what to do next.** Run forecast and backtest. Learn from
   forecast vs reality each time. Explain the biggest misses. Apply step 4b
   and ask before changing settings. Put nothing
   into Reminders or Calendar until the owner confirms the exact sync.
   Apple approval excludes Notion. After approval, run only
   `bin/cashcast reminders sync` and `bin/cashcast calendar sync` for the
   approved apps. Verify both results in the weekly status.
   **Update the investment strategy every week under result 5** when enabled.
   Follow `skills/money-strategy/references/investment-plan.md` and
   `skills/money-strategy/references/weekly-reports.md` for the five-day
   evidence checks, three sequential judge rounds and final review.
   Share only sanitized proposals with reviewers. Keep holds until verified.
   Preserve the original 1-, 3- and 5-year dates. Rerun `bin/cashcast invest-plan`
   after changes. Show the forecast (`#/forecast`) and investment strategy
   (`#/forecast?section=strategy`), including blocked decisions and safe next steps. Never trade.
6. **Verdict: can this weekly replace typing into MoneyWiz, except cash?** Answer yes or no with
   `moneywiz coverage` and `moneywiz diagnose` evidence, and list what still needs a hand entry.
7. **One results page** in Cashcast Weekly (`#/weekly`) covers 1 to 6.
   Verify `bin/cashcast weekly --status` after corrections. Never create
   custom HTML or share access links. Give the owner the exact next actions.
   Refresh the same view on every update. Lead the page
   and chat with **Today** and **Rest of this week** in local dates. Reconcile
   every open item in `bin/cashcast tasks` through Sunday, including non-money
   tasks. Show card payments alongside their funding. Put evidence below. Never append rounds or corrections (owner rule, 2026-11-30).

**Visible without expanding** · After the checklist show the forecast,
category repairs, charge review, investment holds and open decisions.
Apply weekly skill step 4e. Collapse only proof and technical details.
Verify the main page still answers what to do and why with all details closed.

Every question and every hand step explains itself. Include the choices,
consequences and where to act. Every gap is a bug to fix in this session.
Repair missing data immediately and verify each retry. Results first,
improvements second. Follow step 6 for code fixes and public-safe reporting.

Owner rules of 2026-12-20 for the weekly:

- Reuse tabs that are already open and signed in. Never make the owner sign in again.
  Keep all cashcast tabs in one Chrome tab group named "Cashcast". Every tab group an agent
  makes has a clear name.
- When scripted sign-in loops on a CAPTCHA, do not retry. As the fallback, use a Claude in Chrome worker on the
  owner's personal Chrome. In the report, count each page a cloud model reads, per service.
- Check Wise every week through its API (`bin/cashcast api balances wise`). The owner is
  sometimes paid there.
- Accounts held for other people go in `[moneywiz.gift_accounts]`. Money moved in is a Gifts
  expense. They stay out of net worth and the investment check.
- The weekly page is last week's page, updated in place. It has a "What changed since last week"
  section and an "Improvements made this week" section.
- Record only vested, sellable value for a stock plan. Never a "potential" or
  "unvested" value: `api record` refuses such a name.
- After you record live balances, list the recorded names. Remove duplicates with
  `bin/cashcast api record SERVICE --unset NAME` before the strategy runs.
- For earned and spent since a day, use `bin/cashcast moneywiz history`.
