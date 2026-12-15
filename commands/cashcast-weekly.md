---
description: Run the Sunday weekly, fix each failed step immediately and show one results page
allowed-tools: Bash(bin/cashcast:*)
---

The owner's Sunday weekly. Run routine checks independently. For each category ask in chat
before applying labels (weekly step 2d). Other owner steps include
1Password approvals, 2FA codes, consent grants, closing a MoneyWiz window you cannot close, and every
money move (cashcast never moves money). Follow `.claude/skills/cashcast/SKILL.md` "Weekly session"
for the exact commands of each step.

Before asking, identify the seller behind each processor when possible.
Give merchant context and a private item link. Mark tentative matches clearly.
Leave unresolved payments open instead of asking for blind guesses.

When a biller covers multiple services, keep separate manual labels.
Check purchase history and subscriptions with authorized read-only access.
Compare each charge with its receipt, date, currency and previous labels.
Amount or a spending threshold alone cannot identify a service. Flag bundled
bills and unknowns separately. Ask before creating a new category unless the
owner already confirmed its exact path. Never silently substitute a parent.

Apply every workflow correction to the source Cashcast skill, test it and
refresh the installed command. Keep private data out of the skill. Report one
decision per account, with the reason and next date. Never pay a credit balance.
Verify the sign using the card detail page before proposing funding.

The owner expects exactly these 7 results, in this order:

1. **Real data from every bank today.** Fresh downloads of all accounts, cards and investments
   (Wealthsimple, Scotiabank, TD and CIBC as QFX, Wise, E*TRADE, Sun Life, Kraken, Casa, PayPal), and
   today's balances. Investments too: Kraken daily prices and the Sun Life history (their playbooks
   in `connectors/playbooks/`). Name each one you could not get and why. For attended runs, prefer one Playwright batch with
   `actions:site-fetch` and enabled pending providers only. Example for two banks
   `bin/cashcast fetch run td,cibc --headed`. Watch progress, retry only failures,
   and continue with `weekly --after-fetch`. For fallback on Mac with
   regular Chrome approved and browser-read consent, open all pending sign-ins together
   (`node fetchers/src/open-signins.ts --regular-chrome ID ...`, skill step 0b).
   Send one sign-in prompt. Check ready tabs independently and retry only failures.
   For other enabled services use `bin/cashcast fetch run SERVICE` (decision 0018).
2. **MoneyWiz matches the banks from the last analyzed row on. Write it, do not ask.** Run
   `moneywiz sync`, then preview `moneywiz edit --fixes`. The standing instruction
   covers routine sync only. Hold category writes until the numbered chat review.
   Done when a dry run shows 0 to add and `moneywiz diagnose` reads "Last day off: none" per account,
   or each exception is named with its cause. Verify with the banks before you finish: each
   account's balance in the dry run must equal its live site balance read today; a difference
   means an old download, so download again and sync.
3. **The fewest transfers, with easy-to-type amounts** between accounts.
   Use `bin/cashcast transfers --balance …` as a scenario. Follow
   `skills/bank-balances/SKILL.md` sections 2–4 for bills, targets and funding.
   Use only the live site balances read today, never a download's balance.
4. **Charges on the wrong card**: `bin/cashcast cards missed` (totals per card and category, never one
   charge), plus the 30-day view (`--since`), so the owner learns which card to use.
5. **Forecast and what to do next**: `forecast` and `backtest`, suggestions and pivots. Learn from
   forecast vs reality each time: read the `backtest` miss per method and per group. Follow the Method check.
   Keep ties. Only propose a switch if monthly error falls and cumulative error
   does not rise. Confirm before changing settings. Name the biggest misses on the page with what will make them smaller. Put nothing
   into Reminders or Calendar until the owner confirms the direction: `weekly` without `--sync` only
   reads the task sync. After the owner's yes, run `bin/cashcast sync all`.
6. **Verdict: can this weekly replace typing into MoneyWiz, except cash?** Answer yes or no with
   `moneywiz coverage` and `moneywiz diagnose` evidence, and list what still needs a hand entry.
7. **One results page** that covers 1 to 6 in full: a self-contained HTML file in
   `~/.local/state/cashcast/reports/` (private, never published), sent to the owner. Then ask which
   next actions to take. On every later update, rewrite the page from the top: current state only,
   each fact once. The seven results above are work order. Lead the page
   and chat with **Today** and **Rest of this week** in local dates. Reconcile
   every open item in `bin/cashcast tasks` through Sunday, including non-money
   tasks. Show card payments alongside their funding. Put evidence below. Never append rounds or corrections (owner rule, 2026-11-30).

**Visible without expanding** · After the checklist show the forecast,
category repairs, charge review, investment holds and open decisions.
Apply weekly skill step 4e. Collapse only proof and technical details.
Verify the main page still answers what to do and why with all details closed.

Every question and every hand step explains itself (owner rule, 2026-11-22): say what the thing is
in plain words (for example "a MoneyWiz category is the label on a row, such as Housing > Rent,
that its reports group by"), why it needs the owner, each choice and what it changes, and where to
do it.

Closing a data gap (a download, a sync, an edit) is part of the results. Observe each service separately and fix failures immediately. Retry that service before moving on when possible. Use `weekly --after-fetch` after separate site checks. Only after the owner has
the page: work on other improvements (code and logic fixes, PRs, new tasks). Results first,
improvements second (owner rule, 2026-11-22).

Every gap is a bug to fix in this session (owner rule, 2026-12-06): an account off its live
balance, a stale download, a forecast that disagrees with its workbook, a check that reads
"unknown". After the page, fix each one as soon as possible: data gaps by a fresh download and
sync, code gaps by a failing test, the fix and a merged PR, then rerun the step and rewrite the
page. File a `TASKS.md` task only for a gap that needs the owner, and say which step waits on
them.
