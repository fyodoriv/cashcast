---
description: Run the month-end cashcast session (last Sunday of the month) - the full weekly, then every MoneyWiz account and investment synced to 100 % for the month
allowed-tools: Bash(bin/cashcast:*)
---

The owner's month-end session. It runs on the last Sunday of each month (a week later is in the
next month), in place of the weekly; the "Monthly cashcast session (full month)" reminder marks
that day. An explicit request starts the same full interactive session on any day.
Set `CASHCAST_GUIDED_UI=1` for all session commands. Use only the Cashcast UI.
Show the Monthly review timeline above the automatic checks. Hide unfinished results
and any unverified instructions.
Run independent checks in parallel. Keep one writer at a time for shared stores.
Investigate all gaps with approved evidence and current provider reads.
Never ask the owner to look up or enter bank facts. Retry missing reads,
keep the hold if evidence is incomplete and continue other work.
Ask only for necessary sign-ins, access, owner decisions and approvals.
Only the owner enters credentials and codes, grants consent and moves money.

When the owner sets a 95% minimum, automatically resolve each supported decision
in the approved scope with documented confidence of at least 95%. Check the
evidence and verify before and after each change. Never assign a percentage
to “Sure”. Ask the remaining questions in Cashcast, one owner decision at a time.
Keep all approvals and require the full reconciliation below to close the month.

1. **Run the whole weekly first** and follow `commands/cashcast-weekly.md` for its 7 results.
   Include the same card breakdown. Subtract verified scheduled_cents once
   from the remaining bill. Show any optional extra after full bill coverage.
   Include monthly statements in the same attended batch. Continue directly into
   the month-end checks before giving the owner one final action list.
2. **Then close the month to 100 %.** Check every condition and explain any exception.
   - `bin/cashcast moneywiz sync --dry-run` shows 0 to add.
   - `bin/cashcast moneywiz diagnose` "Balance over time" reads "Last day off: none" for every
     account, investments included.
   - `bin/cashcast moneywiz coverage` reads "History gaps since …: none".
   - Each bank and card balance in the dry run equals its live site balance read today.
3. **Statements for the month that just closed.** Reuse verified downloads from step 1.
   For a missing statement from an enabled provider, retry only that service with
   `bin/cashcast fetch run SERVICE --monthly` (decision 0018). For a service it does not cover, download
   the statement (bank PDFs, card statements, E*TRADE, Sun Life, Wealthsimple monthly) with its
   playbook `download-statements` action in `connectors/playbooks/`. Leave out a service in `fetch.monthly` unless
   `fetch plan` says it is due (`fetch run --monthly` with no service names skips it too; name the service to run it).
   Never repeat a live test run on a service that needs a text code when the test does not need it.
   Run `bin/cashcast moneywiz diagnose`
   and read "Statement chain": every closing must lead from the rows, with no breaks.
4. **Investments to the unit.** `bin/cashcast holdings` and `moneywiz diagnose` "Statements
   against MoneyWiz units": every fund and share count agrees. Read each investment account's
   cash on its site and compare it with MoneyWiz.
5. **Avoid duplicate writes.** When two or more accounts stay off after a fresh download and a resync,
   stop resending and continue the review. Read "Gap by month" and "Statement chain".
   Investigate the cause. Fix code with a failing test first or follow the repo's issue rules.
6. **Resolve monthly checks automatically.** Run `bin/cashcast review`. Open
   Monthly review (`#/review`). Use current records for the selected person.
   No manual checkmarks are required. Show which checks passed and group
   missing evidence separately. Only request an actual owner decision.
   Opening a page never verifies a payment or authorizes a change.
   Recheck every open transfer with `bin/cashcast moneywiz transfers` and
   `bin/cashcast moneywiz edit --fixes --dry-run`. Investigate missing bank
   matches, including payments next to statement gaps. Keep conflicting rows
   open for repair. Do not ask the owner to dismiss a gap to pass a check.
   Test card repairs separately with `bin/cashcast moneywiz edit --card-payments-only --copy-only`.
   Check the entire preview and require approval before writing. After a repair,
   repeat the preview, sync dry run, coverage and transfer checks for all groups.
   Resolve missing facts with the relevant provider. Keep unresolved checks open.
   Review statements, minimums, rent card counts, credit, cash sweep, rewards
   and budget. Run `bin/cashcast strategy` for a Pivot and explain what changed.
7. **Finish in Cashcast Weekly** (`#/weekly`). Give each account's close status,
   last day off, statement chain, units and balance reconciliation. Mark the
   month closed only if verified. Recheck the forecast and investment strategy
   after corrections. Give dated actions and the next review date. Never create
   a custom HTML report.

Every gap is a bug to fix in this session, and the forecast learns from the month just closed
(owner rule, 2026-12-06): follow the weekly's "Every gap is a bug" and result 5, and on the page
compare the month's forecast with what happened (income, spending, month-end cash).

Results first, improvements second (owner rule, 2026-11-22). Refresh the local
`bin/cashcast reminders preview` and `bin/cashcast calendar preview` after
month-end changes without asking for a preference. Show the proposed changes.
Put nothing into Reminders or
Calendar until the owner confirms the exact sync. Apple approval excludes Notion.
After explicit approval in chat, run `bin/cashcast reminders sync` and
`bin/cashcast calendar sync` for the approved apps. Verify both results.

Use skills/money-strategy/references/weekly-reports.md for the final checks.
