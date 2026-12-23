---
description: Run the month-end cashcast session (last Sunday of the month) - the full weekly, then every MoneyWiz account and investment synced to 100 % for the month
allowed-tools: Bash(bin/cashcast:*)
---

The owner's month-end session. It runs on the last Sunday of each month (a week later is in the
next month), in place of the weekly; the "Monthly cashcast session (full month)" reminder marks
that day. Do every step without asking questions. The same things stay with the owner as in the
weekly: 1Password approvals, 2FA codes, consent grants, closing a MoneyWiz window you cannot close,
and every money move (cashcast never moves money).

1. **Run the whole weekly first**: follow `commands/cashcast-weekly.md` for its 7 results, in order.
2. **Then close the month to 100 %.** The weekly may stop at "matches the bank"; the month-end
   session goes on until all of these hold, or each exception is named with its cause:
   - `bin/cashcast moneywiz sync --dry-run` shows 0 to add.
   - `bin/cashcast moneywiz diagnose` "Balance over time" reads "Last day off: none" for every
     account, investments included.
   - `bin/cashcast moneywiz coverage` reads "History gaps since …: none".
   - Each bank and card balance in the dry run equals its live site balance read today.
3. **Statements for the month that just closed.** When `fetch.scripts` is on, run
   `bin/cashcast fetch run --monthly` first: a script saves each covered account's newest
   statement, with no AI on the page (decision 0018). For a service it does not cover, download
   the statement (bank PDFs, card statements, E*TRADE, Sun Life, Wealthsimple monthly) with its
   playbook `download-statements` action in `connectors/playbooks/`. Leave out a service in `fetch.monthly` unless
   `fetch plan` says it is due (`fetch run --monthly` with no service names skips it too; name the service to run it).
   Never repeat a live test run on a service that needs a text code when the test does not need it.
   Run `bin/cashcast moneywiz diagnose`
   and read "Statement chain": every closing must lead from the rows, with no breaks.
4. **Investments to the unit.** `bin/cashcast holdings` and `moneywiz diagnose` "Statements
   against MoneyWiz units": every fund and share count agrees. Read each investment account's
   cash on its site and compare it with MoneyWiz.
5. **Stop rule.** When two or more accounts stay off after a fresh download and a resync, stop
   resending. Read "Gap by month" and "Statement chain", find the cause, and fix it in code (a
   failing test first) or file a GitHub issue with the cause, using public-safe details.
6. **One results page** for the month: everything the weekly page holds, plus a "Month closed"
   table (each account, last day off, statement chain, units, live balance against MoneyWiz).
   Save it in `~/.local/state/cashcast/reports/` (private, never published), send it to the
   owner, then ask which next actions to take. Each update rewrites the whole page from the top,
   with no appended rounds and no fact twice (owner rule, 2026-11-30).

Every gap is a bug to fix in this session, and the forecast learns from the month just closed
(owner rule, 2026-12-06): follow the weekly's "Every gap is a bug" and result 5, and on the page
compare the month's forecast with what happened (income, spending, month-end cash).

Results first, improvements second (owner rule, 2026-11-22). Put nothing into Reminders or
Calendar until the owner confirms the direction; then run `bin/cashcast sync all`.

After the last correction, repeat the paired publication in
skills/money-strategy/references/weekly-reports.md for enabled reviews.
Include the close results and keep the same two links.
