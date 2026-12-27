---
description: Run the Sunday weekly, fix each failed step immediately and show one results page
allowed-tools: Bash(bin/cashcast:*)
---

The owner's Sunday weekly. Run routine checks independently. Use Cashcast’s existing Fix categories
view (`#/fixcategories`) for each category decision (weekly step 2d).
Use the signed-in tab or start the app on Mac with `bin/cashcast web --open-categories`.
Show the purchase description and proposed label together for each item.
Use the matched merchant from the bank file. Mark missing names and tentative
matches clearly. Never infer a transfer from similar amounts and dates alone.
Keep private evidence on the owner’s screen. Do not ask from grouped counts
or build another review page. Other owner steps include
1Password approvals, 2FA codes, consent grants, closing a MoneyWiz window you cannot close, and every
money move (cashcast never moves money). Follow `.claude/skills/cashcast/SKILL.md` "Weekly session"
for the exact commands of each step.

Before asking, identify the seller behind each processor when possible.
Show merchant context in the private view. Mark tentative matches clearly.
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
   in `connectors/playbooks/`). Name each one you could not get and why. Leave out a service in `fetch.monthly` unless `fetch
   plan` says it is due: show its last value with that date, and do not say it was checked this week. Never repeat a live test
   run on a service that needs a text code when the test does not need it. For attended runs, prefer one Playwright batch with
   `actions:site-fetch` and enabled pending providers only. Example for two banks
   `bin/cashcast fetch run td,cibc --headed`. Watch progress, retry only failures,
   and continue with `weekly --after-fetch`. For fallback on Mac with
   regular Chrome approved and browser-read consent, open all pending sign-ins together
   (`node fetchers/src/open-signins.ts --regular-chrome ID ...`, skill step 0b).
   Send one sign-in prompt. Check ready tabs independently and retry only failures.
   For other enabled services use `bin/cashcast fetch run SERVICE` (decision 0018).
2. **MoneyWiz matches the banks from the last analyzed row on. Write it, do not ask.** Run
   `moneywiz sync`, then preview `moneywiz edit --fixes`. The standing instruction
   covers routine sync only. Hold category writes until the in-app review.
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
   **Update the investment strategy every week under result 5** when enabled.
   Follow `skills/money-strategy/references/investment-plan.md` before the judge rounds.
   Follow skills/money-strategy/references/weekly-reports.md for results 5 and 7.
   For enabled reviews publish both pages with CASHCAST_PUBLISH_SUNDAY=1
   after all corrections. The default user's existing sunday_file overrides
   the generic path below. Verify both saves and the visible proposals.
   Compare holdings and gains or losses with the last review. Reconcile
   completed trades and verify the reserve after later dips. Refresh the
   calendar and explain progress against the original 1-, 3- and 5-year dates.
   Keep the same private `out/investment-strategy.html` and `out/investment-strategy.md`.
   Link both by absolute local path. Never make dated copies or a new plan
   for each round. Preserve holds until failed checks pass. Never trade.
   When the investment review is enabled, run three sequential judge rounds in
   this weekly session. Start with the gated reinvestment summary. Use an independent
   reviewer for each round if available. Give reviewers only a sanitized proposal
   and relative risk flags. Keep personal values, provider names and files private.
   Revise the proposal after each critique before sending it to the next reviewer.
   1. Check liquidity, family and housing reserves, and paid or pending orders.
   2. Review the entire allocation. Compare doing nothing, redirecting contributions,
      trimming holdings and replacing the portfolio. Include downside and overlap.
   3. Check tax room, costs, the no-sale alternative and investing now versus fixed
      instalments. Preserve original dates and prior holds. Never start an order.
   Report each verdict, revision and final decision on the private weekly page.
   Distinguish the engine's three rule checks from independent critiques. If a
   reviewer or required data is unavailable, state the gap and keep the hold.
   After the final forecast and judge rounds, apply any revised planning text
   to the existing private strategy profile. Preserve owner settings and dates.
   If inputs or advice changed, rerun `bin/cashcast invest-plan` and verify the
   saved path, review date and milestones from consent-gated output. Keep blocked
   actions on hold. If refresh fails, mark the report stale and explain why.
   A retry replaces this week's review. It never starts a new allocation.
6. **Verdict: can this weekly replace typing into MoneyWiz, except cash?** Answer yes or no with
   `moneywiz coverage` and `moneywiz diagnose` evidence, and list what still needs a hand entry.
7. **One results page** that covers 1 to 6 in full: a self-contained HTML file in
   `~/.local/state/cashcast/reports/<user>/sunday.html` (private, never published), sent to the owner. The same report
   is the Weekly view of the local web app: print its link (`#/weekly`; `bin/cashcast weekly` prints the line) and
   quote `bin/cashcast weekly --status` as the sync status. No standalone file is written unless `weekly.standalone_file` is on (off by default). Then ask which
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
page. File a GitHub issue only for a gap that needs the owner. Keep private details in the local review. Say which step waits on
them.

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
