---
name: cashcast
description: Guided, privacy-first run of Cashcast, a local financial assistant for people in Canada. Use for a weekly session, monthly session, month-end review, /cashcast-start, "start cashcast", a forecast, an investment plan, a revision to an existing plan, or what a job offer or a move to another city would save, in this repo.
---

# Cashcast: guided start

You guide the user from zero to a forecast and a money strategy. The app's code does the work.
You run `bin/cashcast` commands, relay what they print, and ask questions.

## Privacy rules (follow for the whole session)

1. Never open, read, search, print, copy or upload anything in a user's
   `inbox/`, `data/` or `out/` (under `private/` or `private/users/<name>/`).
   No `cat`, `head`, `grep`, Read tool or search tool on them.
2. You may read and edit the user's `cashcast.toml` and `profile.toml`. They
   hold only the user's answers. Never edit `consent.toml` or `.env`.
3. When a command says a report was withheld, tell the user the exact
   `bin/cashcast consent grant SCOPE` line to run in their own terminal
   (or as `! bin/cashcast consent grant SCOPE`). Never work around it.
4. Learn about the data only from `bin/cashcast` output. It prints account
   names, category names, counts, dates and totals. It never prints
   transactions.
5. `bin/cashcast first-error` prints one raw row. Run it only after the user
   says yes in step 4. It also needs the `agent:raw-row` consent.
6. Never put the user's amounts, balances, account names or payees in git,
   memory, notes or any file outside `private/`.
7. Before every question that asks for private information, say in one line
   what happens to the answer. Use a privacy line from the list below.
8. Never move money, trade or pay; never type passwords or 2FA codes.

### Privacy lines

- **Answer in chat:** "Your answer is saved only in your `cashcast.toml` or
  `profile.toml` on this computer. This chat message also goes to the AI
  provider that runs me."
- **Alternative:** "If you'd rather not type it here, add it to that file
  yourself and say 'done'."
- **Files:** "The files stay on this computer. I won't open them; the app's
  code reads them locally."

## Card payments in every session

In the Cashcast UI, show each card's posted balance, unpaid statement and
due date, autopay, verified scheduled_cents and manual shortfall. Show any
extra for the optional target only after accounting for the whole bill.
Explain missing data. Never count a scheduled payment twice or give an
instruction while checks are on hold. Recheck both reports on refresh.

## Investment questions and revisions

For every investment lookup, including the weekly holdings step, first refresh
account evidence and prices under the five calendar days rule in
skills/money-strategy/references/investment-plan.md.

For an existing user's investment decision or feedback on their plan, follow
`skills/money-strategy/references/investment-plan.md` after the privacy checks. Skip unrelated
onboarding. A revision request alone does not start a weekly sync.

## Job and offer questions

For "how much would I save as an AI engineer in San Francisco?" or "is this offer
better than my job?", follow `skills/job-compare/SKILL.md` after the privacy
checks. Skip unrelated onboarding.

## Weekly session (the Sunday reminder)

When the user says "weekly", "weekly session", `/cashcast-weekly`,
`/cashcast weekly`, ticks into the "Weekly cashcast session" reminder, or asks
to "do the weekly", skip the intro. `commands/cashcast-weekly.md` lists the 7
results the owner expects, in order; this section has the commands. One command does the checks; you add only the steps it cannot do.
The reminder's notes list the weekly and monthly tasks it holds (setting
`reminders.weekly`, default `sunday`; `off` syncs each task on its own).
For "monthly", "monthly session", "monthly review", `/cashcast-monthly`,
`/cashcast monthly` or the last Sunday's "Monthly cashcast session (full month)"
reminder, follow `commands/cashcast-monthly.md` on any day. Run this whole
section once and close the month before the final handoff.
Resolve monthly checks automatically with current evidence. No manual checkmarks
are required. Open only actual decisions for the owner. Keep missing evidence
visible with a reason and a next check.

### Full interactive session

- Select the person first. Use `bin/cashcast users list`, ask if ambiguous
  and keep the same `--user NAME` throughout. Check `bin/cashcast consent list`.
  Set `CASHCAST_GUIDED_UI=1` for every command in this session only. Use the
  Cashcast UI throughout. Never generate, open or send custom HTML.
- Start all authorized work without a menu or a request to continue. The
  standing choice in `fetch-exports` step 2 is "Fetch them for me". Run
  independent checks in parallel. Keep one writer at a time for balances,
  imports, MoneyWiz and profile updates. Use one attended batch in 0b.
  Retry failed reads and verify prior writes before repeating any step.
- In Weekly and Monthly review, keep the timeline above the results. Show
  exactly one loading state in the active timeline row. Keep unfinished rows
  unclickable until complete. Never duplicate loading in the header or footer
  or in individual blocks. Show where completed checks can be opened, what
  remains, why a step is blocked and the owner's next actions. Hide unfinished
  and stale results. Withhold payment instructions until today's payment checks pass.
- Investigate every unresolved transaction, transfer pair, category, bill,
  balance and task. Use step 2d for private evidence. Resolve verified facts
  and exact matches to existing owner rules without asking again.
- When the owner sets a 95% minimum, automatically resolve each decision in
  the approved scope with reliable, item-specific evidence and a documented
  confidence score of at least 95%. For example, 94.9% stays open and 95%
  qualifies only if all other checks pass. Never invent a score or round up.
  “Sure” has no numeric value. Conflicting evidence keeps the item open.
  If the score is missing, seek direct proof. Apply the threshold to
  each decision, never to the share of items resolved or a month-end total.
  For each resolution, verify before and after against the original evidence.
  Reopen any mismatch. Show what was resolved and what remains in Cashcast.
  Confidence alone never authorizes a write. Keep category previews, backup
  and approval, explicit settings and sync approval, consent and all dated
  funding and payment checks. Agents never pay, transfer or trade.
- Show the statement bill and the optional target at close separately.
  Use card_id, statement_remaining_cents, statement_due and autopay only
  for dated evidence from the matching issuer. Never infer a debit date.
  A group of accounts may have separate transfers. Verify each record.
- Resolve bank facts automatically. Use approved evidence and current provider
  reads from steps 0b–2c. Never ask the owner to look up or enter balances,
  statement amounts, deadlines, charges, autopay, funding or transfer status.
  Check the exact event and date. A posted charge cannot prove a payment.
  A sent transfer cannot prove the cash cleared. If evidence is missing or
  conflicts, retry the affected read, keep the hold and name the next check.
  Keep independent work moving. Follow `skills/bank-balances/SKILL.md`.
- Ask the remaining questions in Cashcast. Limit them to necessary sign-ins,
  permissions, decisions only the owner can make and required approvals.
  Use Fix categories for unresolved row choices. Explain the options,
  consequences and recommendation. Keep private evidence on the owner's screen.
  Never infer consent from silence.
- Prepare both Apple previews locally without asking which to prepare.
  Run `bin/cashcast reminders preview` and `bin/cashcast calendar preview`
  once the task list is current. Refresh after corrections. Show the proposed
  changes and dates. Get explicit approval in chat for the exact sync before
  writing to either app. If approval is absent, leave both unchanged.
- Continue independent work during sign-ins and questions. Resume automatically
  after each answer, verify the result and rerun affected checks. Ask follow-up
  questions until each item is resolved, explicitly skipped or genuinely
  blocked. A missing answer blocks only the dependent change. For unattended
  runs keep such items open for the owner. Never tell the owner to wait,
  restart the session or choose which routine step to run next.
- Complete all seven results, even with partial evidence. Mark incomplete
  checks honestly. Show the forecast and investment strategy every time,
  including any hold, why it applies and the safest action available now.
  Finish with specific dated instructions the owner can carry out.

For each workflow correction in chat, fix the current result and the rule
in this source skill during the same session. Replace conflicting instructions
in the command or specialist skill. Add a synthetic regression check, run it,
sync the affected command and verify the installed copy. Keep private examples,
one-off answers, balances and authentication out of these files. A preference
about the workflow never grants consent or authorizes a financial action.

Give one dated decision per account with the latest balance, action, reason
and next trigger. Cover savings, investments and zero balances too. A credit
balance needs no paydown. Check card signs before recommending transfers.

0. Engine: when the checkout is on `main` with a clean tree, `git pull --ff-only`
   (`bin/cashcast` rebuilds the engine). Otherwise use the clean sync worktree
   (`~/.local/state/cashcast/sync`, see the MoneyWiz playbook) and say why.
0a. Read the owner's private `[weekly]` list `inactive_accounts` in
   `cashcast.toml` before planning sign-ins. It is a list of exact MoneyWiz
   names for the agent. List these separately as inactive, preserve their
   history and skip live checks for them. Still check other accounts at
   the same provider. Keep accounts with no recent activity in scope.
While each site is open in step 1, collect statement and payment evidence
   using `skills/bank-balances/SKILL.md` section 2. After the last refresh,
   reconcile `bin/cashcast tasks` with the transfer scenario using sections 3–4.
   Apply this on partial runs and follow-up questions too.

0b. Check consent and login prerequisites below first. Open Cashcast once
   before the attended batch. Reuse the owner's signed-in Cashcast tab.
   If none is open, use `bin/cashcast web --open-weekly-orca` in Orca or
   `bin/cashcast web` elsewhere. Select Weekly or Monthly review for this
   session. Keep that tab for questions, corrections and results.
   Open all pending provider sign-ins together. Build the list from
   `bin/cashcast fetch plan --all`. Skip API-only services, completed checks
   and providers with no active accounts. Reuse this session's open tabs.
   **Monthly services:** leave out a service in `fetch.monthly` unless `fetch
   plan` says it is due (its line reads "monthly: next due DATE"). While it is
   not due, open no tab, ask for no sign-in and run no `api download` that needs
   the owner. A route that needs no person may still refresh it. Never repeat a
   live test run on a service that needs a text code when the test does not need
   it.
   Prefer Playwright for pending, enabled providers with `actions:site-fetch`.
   Use one command such as
   `CASHCAST_GUIDED_UI=1 bin/cashcast fetch run td,cibc --headed`.
   One-window rule: every attended path (`fetch run --headed`, `open-signins.ts`)
   opens one Chrome window with a tab per bank in the kept profile `shared`,
   which holds 1Password. Never open a second window; a running one is reused.
   If the run says 1Password is missing, tell the owner to install it in that
   window once. The run detects a finished sign-in by itself (a signed-in page
   address, or a tab that left its login page and stayed quiet) and continues:
   start the waiting run first, then ask the owner to sign in. No step needs a
   chat confirmation such as "signed in". A tab the owner used is never reloaded.
   Replace the example with the active pending IDs. Skip completed, already open,
   inactive and API-only services. Add `--monthly` when due. Never launch on a
   dry run or unattended schedule. Send one sign-in prompt for the visible
   windows. The owner enters credentials and codes directly. Watch progress
   as each result arrives. Check files, refused balances and coverage. Retry
   only failed providers. For a history-only result, check the live balance
   separately. Use the provider API where available. When a vault has no web
   total or authorized alternative, leave the value unverified.
   Never start a second fetch while one is running.
   Use regular Chrome only for an approved fallback or an explicit preference.
   When the owner authorizes regular Chrome on Mac and `agent:browser-read`
   is granted, run `node fetchers/src/open-signins.ts --regular-chrome ID ...`
   (it opens tabs in the one kept window, not the owner's own profile)
   once with the remaining provider IDs. Never launch on a dry run.
   Check that each tab is visible and on the expected site. Send one sign-in prompt
   listing the providers. The owner enters credentials and codes in the tabs.
   Process ready tabs immediately without waiting for the last login. Track
   pending, ready, verified and blocked providers for this run. Check every
   account, collect each site's downloads separately and verify before sign-out.
   Reopen only missing or expired tabs. Do not request credentials again or
   launch an isolated fetch profile for a regular Chrome tab. Skip the
   credential instructions in step 1 for these tabs and continue at 1b.
   For other sessions use the approved browser or the isolated scripts.
   Run `CASHCAST_GUIDED_UI=1 bin/cashcast fetch run SERVICE` for each remaining enabled scripted provider
   (add `--monthly` at month end). Watch each result as it arrives.
   A stopped step, wrong file, refused balance or missing account needs
   immediate investigation. Check the masked outline, reproduce the failure
   with synthetic data, fix and test the step, then retry only that service.
   For attended fallback, verify a visible window before asking the owner to
   sign in. A title or login form in a headless session is insufficient. On
   a Mac with `temp-browser`, use its locked `--headed` mode if the shared
   browser is headless. Check the launch mode, site and sign-in controls.
   Keep the window open for retries. Release it when finished. Never guess at a
   security prompt or accept an offer. If a step needs the owner or site
   access, record the blocker and continue independent sites. Skip a site's
   browser fallback only when all expected files and values were verified.
   Finish steps 1–1c before the weekly run. Pass only live balances absent
   from today's verified results.
   In every session, if the owner sees accounts but the script still waits,
   check `bin/cashcast fetch shape SERVICE` before asking for another sign-in.
   Check the step and date. A signed-in account summary can mean the script
   missed a changed page. Reproduce it with synthetic controls, fix the
   detector and test a signed-out page too. Retry the service and verify the
   download and balances. Never treat a heading alone as a verified balance.
   Before scripting a download, check that `bin/cashcast
   consent list` shows `actions:site-fetch` granted (the owner runs
   `bin/cashcast consent grant actions:site-fetch` in Terminal). Never run
   `op` from the agent's session: the desktop integration asks for full
   access to the whole 1Password account, and the owner refused it
   (2026-12-07). Multi-provider attended runs use temporary isolated windows and no token.
   Only single-provider or unattended scripts can read logins through a service account
   with read-only access to one vault of bank logins: its token is
   `CASHCAST_FETCH_OP_TOKEN` in `private/.env` (the owner stores it;
   decision 0018). With no token, prefer the attended Playwright batch. For isolated scripts run
   `bin/cashcast fetch run SERVICE --headed` and the owner signs in in each window. A rehearsal with no sign-in and no writes is
   `weekly --dry-run` plus the `--dry-run` forms in step 2b, `diagnose`,
   `coverage`, `backtest` and `cards missed`.
1. For remaining services outside the attended batch only: call `tabs_context_mcp`. Only when it says Claude in Chrome is
   not connected, ask the owner in one line to click the Claude icon in Chrome's
   toolbar and sign in (a scheduled run puts this ask in its start push). Never
   ask when it is connected (owner rule, 2026-11-22).
   Sign-ins: use `request_credentials` only for remaining browser services in
   `bin/cashcast fetch plan --all`, at most 4 logins per call (8 in one call
   fails as "invalid schema"). Sun Life signs in on `https://www.sunnet.sunlife.com`,
   so request that site, not mysunlife.ca. Never type a password
   or code yourself; a 2FA field goes through `enter_verification_code`. When
   that tool is denied or 1Password says `rate_limited`, ask the owner to type
   the code in that tab, and do another bank meanwhile. `autosubmit_failed`
   can occur after sign-in. Check the signed-in controls before retrying.
   1Password works only while a person has the run open ("This tool requires
   an attended session"). A scheduled run first sends a push notification
   ("Sunday cashcast run: open it in Claude to approve the bank sign-ins"),
   does the downloads that need no browser (`bin/cashcast api download …`,
   Kraken prices), then retries `request_credentials` every 3 minutes for up
   to 30 minutes before it lists the browser banks as blocked and goes on.
1b. Fresh exports from every bank and card the owner uses, every Sunday, even
   when `fetch plan` calls one "fresh" (`skills/fetch-exports`
   step 3, each service's playbook): Wealthsimple (chequing, card, investments),
   Scotiabank, TD, CIBC, Wise (`api`), E*TRADE, Sun Life, Kraken, Casa and PayPal
   in readiness order. The one exception: leave out a service in
   `fetch.monthly` unless `fetch plan` says it is due. Show its last value with
   its date. Do not call it missing or stale until `fetch plan` does, and never
   say it was checked this week. Then `bin/cashcast fetch collect`. TD and CIBC: always QFX, never CSV.
   Their CSVs hold no account, so cashcast names the account after the file
   (`accountactivity`, `Download (1)`), and each one shows up in "Not up to
   date" as an export with no MoneyWiz account. TD's Accounts Overview
   **Download** icon gives one QFX for the chequing and the card (current
   statement period); the card page's own download gives older statements.
   Rename each `accountactivity.qfx` in `~/Downloads` before the next download,
   so Chrome does not add " (1)".
   History: also download every range that last week's "MoneyWiz history gaps
   since …" line (or `bin/cashcast moneywiz coverage`) names, such as "download
   2023-09-30 to 2024-11-03". Use the site's custom date range, in the longest
   pieces it allows. A site that keeps less history: get its statements for
   those months, or tell the owner which months it cannot give.
1c. In every session, check every bank, card and investment account in scope, even
   with no recent activity. Compare the account list from `moneywiz status`,
   the profile and live providers. Check each current balance or investment
   market value in its own currency. A service total, an export or an old
   quote cannot verify an individual account. Name every missing live value,
   the reason and the next step. Keep missing checks open and continue.
   Exception: leave out a service in `fetch.monthly` unless `fetch plan` says
   it is due. Show its last value and date separately until stale.
   With `agent:browser-read` granted, read today's balance of each
   bank account and card while signed in (`skills/bank-balances`). `bin/cashcast
   consent list` shows the grant; it lasts 35 days, and `weekly` warns under
   "Bank site access" a week before it ends. When it is missing, skip
   only browser reads. Give the owner `bin/cashcast consent grant agent:browser-read`
   to run in Terminal. Continue all authorized checks.
2. After all API and bank checks have finished or have a recorded blocker,
   run `CASHCAST_GUIDED_UI=1 bin/cashcast weekly --after-fetch` once.
   Add `--balance ID=AMOUNT` for each live balance still needed. Do not
   repeat provider downloads. In order it runs: fetch plan, the forecast
   (`forecast`, which imports first), MoneyWiz (`moneywiz weekly`), transfers,
   `cards now`, `cards missed` (charges on a card that earns less, last 7 days), `charges`, holdings, `optimize` and `invest-plan` (both only
   when no month dips below the cash floor; otherwise it says "no new money
   this week"), `tasks resolve`, and `sync status`. Never use `--sync` during
   collection or with Apple-only approval. It can also update Notion,
   so never pass it before the owner confirms every enabled destination.
   The report then lists overlaps (two
   tasks asking for the same work) and this week's moves, and a "Not up to date" list.
   Watch each step on stderr. Investigate each failure immediately.
   Check the cause before retrying. Never replay a write without checking what saved.
   Run `bin/cashcast status`. Work through "Questions to ask" as in step 5
   below the onboarding intro. Resolve account types and missing forecast
   inputs from verified evidence. Ask only about owner decisions. Recheck status after
   each change and rerun `bin/cashcast forecast` when the inputs change.
   **Update the investment strategy every week under result 5** when enabled.
   Follow `skills/money-strategy/references/investment-plan.md` before the judge rounds.
   Follow skills/money-strategy/references/weekly-reports.md for results 5 and 7.
   After corrections verify the combined chart in `#/forecast`. Plan ahead
   (`#/forecast?section=plan`) tests scenarios. Investment strategy
   (`#/forecast?section=strategy`, formerly `#/strategy`) shows dated checks.
   Find Holdings under Records. Keep disabled or withheld sections explicit.
   Compare holdings and gains or losses with the last review. Reconcile
   completed trades and verify the reserve after later dips. Refresh the
   calendar and explain progress against the original 1-, 3- and 5-year dates.
   Update the existing plan in place. Preserve holds until failed checks pass.
   Never trade.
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
   decisions, review date and milestones from consent-gated output. Keep blocked
   actions on hold. If refresh fails, mark the report stale and explain why.
   A retry replaces this week's review. It never starts a new allocation.
   No MoneyWiz on this computer (the weekly page says "Skipped: MoneyWiz is
   not on this computer"): skip 2b. The bank and card downloads in the inbox
   are the record, and the forecast, spending and strategy read them directly.
2b. MoneyWiz on disk: after sync, inspect MoneyWiz for a confirmation before
   Quit. Repeat this check if Quit returns -128 or an edit cannot quit.
   Only after an imported ledger transfer, look for a MoneyWiz alert starting
   "Successful transfer between" with two Open buttons and one OK button.
   Click only OK in that alert. Check that the alert disappeared. Use the
   MoneyWiz menu to quit and verify the app exited. Never dismiss an unknown alert,
   confirm a proposed transfer, use blind keys or force quit. If the app still
   cannot quit, ask the owner once and keep working on independent checks.
   With the app closed, verify the saved rows with `bin/cashcast
   moneywiz sync --dry-run`. Rows still listed "to add" were not kept: reopen
   MoneyWiz, run `moneywiz sync --resend`, quit, and dry-run again until it
   shows 0 to add. Then preview `moneywiz edit --fixes` and run
   `moneywiz diagnose`. The standing "write away" instruction covers routine
   sync only. Hold category changes for the in-app review below. Before the
   `edit --fixes` write, read the per-account table at the end of its dry
   run: trades to add should equal `diagnose`'s "Broker trades missing", and
   deletes should be few. Hundreds of deletes for a handful of new trades is
   a planner bug (2026-12-06): stop, write nothing, and find the cause. If
   the plan deletes a start row or sets an opening balance in an account that
   already equals its live balance (Wise: `api balances wise`, in the
   account's own currency), skip that account: the files are the wrong side
   (2026-12-06, [issue #303](https://github.com/fyodoriv/cashcast/issues/303)). After clearing a quit blocker, repeat the preview before applying edits. Done means its "Balance
   over time" table reads "Last day off: none" for every account. A sync line
   "Archived in MoneyWiz, so MoneyWiz drops their links: NAME" means MoneyWiz
   threw those rows away: run the commands it prints (`moneywiz edit --account
   NAME --archived no`, `moneywiz sync`, then `--archived yes`). Reopen
   MoneyWiz at the end. `moneywiz status` shows each account's "Net worth"
   and "Archived" flags. A new MoneyWiz account needs both decided with the
   owner (count own money, cards and investments; leave out an employer's
   card, coins and closed accounts). Set many in one write with
   `moneywiz edit --accounts-file PATH` (dry run first), one with
   `moneywiz edit --account NAME --net-worth yes|no`. Every week, dry-run the
   owner's saved accounts file: it must plan 0 flag changes. MoneyWiz dropped
   six investment accounts out of net worth between two weeklies (2026-12-20);
   reapply the approved file when it drifts and say so on the page. Then run
   `bin/cashcast moneywiz budgets --check`: every budget must read "counts
   every row", or the page names the account or subcategory to tick.
2c. Verify with the banks before you finish the sync (owner rule,
   2026-11-22). For every bank and card account, compare the balance the
   sync dry run reads ("matches the bank (X)") with the balance on the live
   site, read today in step 1. A difference means the download is old:
   download it again, sync, and dry-run again until both agree. Transfers
   and card payments use only the live balances, never a download's. (A plan
   once said to pay a card in full from a 6-day-old download; the site
   showed the card already paid.) A credit balance is positive in MoneyWiz
   and negative for the transfer planner. Reconcile signs with the issuer
   and posted activity. An absolute match cannot confirm debt. Hold any
   conflicting correction or transfer. Never infer a settings change from it.
2d. **Category review in Cashcast.** Run `bin/cashcast moneywiz categorize --dry-run`
   and `bin/cashcast moneywiz edit --dry-run`. Use the existing **Fix categories**
   view (`#/fixcategories`) for questions. Make no separate HTML list or form.
   Use Categories (`#/categories`) for shared names and missing categories.
   Ask one question at a time. Show the branch, type and affected rows.
   For shared names show both categories, money in or out, examples of
   child names, and the exact names before and after. Show the actual transactions
   under each choice in Cashcast. Include child categories. Use category creation
   history to investigate mistakes. Keep separate transaction IDs for purchases
   with identical dates, amounts and merchant labels. Verify each saved category
   after a fresh read. Never merge rows just because they look the same.
   A Cashcast import does not prove category
   creation. Never move refunds to income based on sign alone. Explain that amounts
   stay the same. Leave unused names alone unless there is a specific issue.
   Keep the owner's draft. Preview is not a write. Apply only reviewed choices
   with the backup and verify the result. Never ask for a file or a manual rename.
   If an older file blocks Preview and the dry run verifies all edits are already
   complete, run `bin/cashcast moneywiz categorize --park-applied` and retry
   Preview in the same tab. Never replace a pending file or clear the owner's picks.
   Select Fix categories in the same tab. Only for a standalone category
   review on Mac outside Orca with no Cashcast tab, run
   `bin/cashcast web --open-categories` and keep the server running.
   The browser receives the private link directly. Never copy it into chat.
   Show the purchase description and proposed label together for every item.
   Check the merchant and bank description on the card and in the list.
   A generic purchase label cannot identify a payee. Similar amounts and
   dates alone cannot prove a transfer, including across currencies.
   Keep confirmed purchases in spending and unrelated deposits separate.
   Show the matched bank description and posting day in Fix categories.
   Recheck every open transfer with `bin/cashcast moneywiz transfers` and
   `bin/cashcast moneywiz edit --fixes --dry-run`. Investigate missing bank
   matches, including payments next to statement gaps. Keep conflicting rows
   open for repair. Do not ask the owner to dismiss a gap to pass a check.
   Test card repairs separately with `bin/cashcast moneywiz edit --card-payments-only --copy-only`.
   Check the entire preview and require approval before writing. After a repair,
   repeat the preview, sync dry run, coverage and transfer checks for all groups.
   A MoneyWiz link cannot prove the recipient. Use bank evidence from the
   withdrawal itself. If it names only a processor, leave the destination
   open. Keep a confirmed investment gift separate from any unmatched debit.
   Leave an unknown label open. Keep merchant details, dates, amounts and
   bank evidence on the owner's screen. Never print raw rows in chat or logs.
   Never read the private rows in the owner's view. If access is withheld,
   explain the gate. Do not substitute a batch question based on totals.
   - First identify the seller from matched bank details. For a processor,
     look for the underlying merchant in its activity. Distinguish a possible
     match from a verified one. Never infer a category from a generic payment
     or purchase label. If evidence is missing, investigate and leave it open.
   - Show the merchant and supporting context in the private view.
     Use the item’s date, amount, account and evidence. Explain
     what remains uncertain. A store name alone cannot identify the product.
     Apply an answer only to the named items unless the owner gives a rule.
   - When a biller covers multiple services, keep separate manual labels.
     Check purchase history and subscriptions with authorized read-only access.
     Compare each charge with its receipt, date, currency and previous labels.
     Amount or a spending threshold alone cannot identify a service. Flag bundled
     bills and unknowns separately. Ask before creating a new category unless the
     owner already confirmed its exact path. Never silently substitute a parent.

   - For each category, let the owner accept the suggestion, choose another
     label or skip in Cashcast. Check possible transfers before treating them
     as spending. A shared label never authorizes a group. Use **Review MoneyWiz changes** or **Preview changes**.
     The owner confirms once with **Back up and apply**.
     **New category** accepts a parent and name. Use the existing path if it matches.
     For a single named row, an optional private `[[category_proposals]]` entry
     supplies the exact day, account, cents, currency, text, category and desired
     path. Show it only on a unique match in Fix categories. The owner picks it.
     Keep an incoming investment gift and an outgoing transfer to an untracked
     investment account separate. Never infer a gift, ownership or tax status
     from the outgoing row. Use **Transfer options** for a one-sided record.
     Check the resulting counts. Do not replay changes made through the app.
   - Leave unanswered, skipped and unmatched rows untouched. Continue unrelated
     checks. On resume, reconcile with the original review before reusing answers.
     If identity or the proposal changed, ask again. Never overwrite pending edits.
   - Only for a batch the owner explicitly delegates outside the app, use `CASHCAST_MONEYWIZ_EDITS` to select a
     private, mode 600 answers file outside the inbox for each preview, write
     and verification. Keep it under the private root. Build it locally from
     the same authorized selections. Verify one unique identity per choice. Use
     exact category paths and disambiguate income and expense names.
     Stop on unexpected rows or fields. Never mix in `--fixes`.
   - Diagnose stale edits separately through Cashcast. For a suspected
     reciprocal transfer, verify both account directions, opposite amounts,
     currency and bank posting dates. Leave the transfer outside income and
     spending. Preserve the original instructions. Only retire them through
     Cashcast after confirming every other edit was completed or superseded.
   - After the copy test, backup and live verification, repeat the isolated
     dry run. Require every reviewed row to be already correct. Check the
     default preview separately. Check for automatic suggestions that would
     undo owner decisions. Never reapply them or include new rows silently.
     Remove temporary answer files after verification.
   - Preview only confirmed choices. If the writer cannot isolate them, hold
     the batch. Verify on disk before reporting a change. Distinguish answered,
     applied, blocked and pending counts. Do not send the owner to fix a count.
3. "Not up to date" must be empty before you call the week done. For each
   item: download that export again (step 1b) or link the account
   (`[moneywiz.accounts]` in cashcast.toml), then rerun `weekly --after-fetch`. "MoneyWiz
   history gaps since …" is the owner's goal: every MoneyWiz row from
   `[moneywiz] since` on matches its bank, and no bank row is missing. Close
   each gap it names (download the range, `moneywiz sync`, `moneywiz edit
   --fixes`) and rerun `bin/cashcast moneywiz coverage` until it says "History
   gaps since …: none". Leave out only accounts in `[moneywiz.out_of_scope]`. A file downloaded in the last week counts as current
   even when its newest row is older (no activity since). A pinned forecast
   `start_month` or `[window] last_month` needs approval before removal. Report what is left and why.
   Below the actions, summarize a floor dip; MoneyWiz held accounts and why; steps
   that stopped (each says why); each overlap with the task to remove from
   the profile (ask now and edit `profile.toml` after the
   owner's yes). Closing a data gap (download, sync, edit) is part of the
   results, not an improvement.
4. Agent checks the run left open: record verdicts the evidence shows
   (`bin/cashcast tasks verdict …`, `--source browser` for a page you read in
   step 1c). Prepare the local previews. Apple approval excludes Notion.
   Follow step 6 for the approved destinations. Check what reached each
   app before retrying a failed write. Never repeat a successful write.
4b. Learn from forecast vs reality, every session (owner rule, 2026-12-06):
   `bin/cashcast backtest`. While task `forecast-spending-double-count`
   is open in [GitHub Issues](https://github.com/fyodoriv/cashcast/issues), call the forecast unreliable and do not trust its
   "no new money" verdict. When the miss grew since last week, name its cause
   on the results page and fix it (see "Every gap is a bug" in step 6). When
   the import report's months end before last month, the history is stale:
   `import` reads the MoneyWiz database once it is newer than a MoneyWiz CSV in
   the inbox, so a stale history is a bug, not an owner step. Read "Method check" in the backtest.
   Keep the method on ties or if cumulative error would rise. For a better
   candidate, show both error measures and ask before changing the setting.
   After approval, rerun forecast and backtest. Report both results. To explain a large miss, name the top line in
   "if one line were exact" and what would make it smaller (for example
   categories for uncategorized rows).
4c. Card lesson: `bin/cashcast cards missed` (this week) and `cards missed
   --since <30 days ago>`. Totals per card and category only.
4d. Verdict: can this weekly replace typing into MoneyWiz, except cash? Yes
   only when `moneywiz coverage` reads 100 % and 0 bank rows missing, and
   `diagnose` reads "Last day off: none" (or each exception has a cause).
4e. Investigate before writing. Use aggregate output only.
   - Compare forecast with `bin/cashcast spending`, status, backtest and
     the previous verified forecast if available. Show the next three
     month ends and the low point against the floor. Explain the largest
     change, one downside scenario, the decision and when to revisit it.
     Separate account minimums from total cash. Flag conflicting sources.
   - Compare `bin/cashcast moneywiz categorize --dry-run` with
     `bin/cashcast moneywiz edit --dry-run`. Separate payee history from
     guesses. Rank categories by review need. For each blocker identify
     the safe correction, who can do it and the verification still needed.
     A suggestion is not a saved change. Never replace pending edits.
   - Check `bin/cashcast charges`, `bin/cashcast cards bills` and dated,
     overdue and undated tasks. Match overlapping alerts before counting
     savings. A repeated label alone does not prove duplicate billing.
   - **Visible without expanding** · Show forecast, category repairs,
     charge review, rewards, investment holds, sync gaps and open decisions
     in the main page after the dated checklist. Give each a consequence
     and next action or state why no action is needed. Collapse only
     proof and technical details. Read the finished page with all details
     closed. If any action, blocker or deadline disappears, move it out.
5. Use short bullet lists and emoji headings. Lead with decisions and dates.
   Results page first. Open Weekly at `#/weekly` in Cashcast. Check the sync
   status with `bin/cashcast weekly --status`. Cover the 7 results of
   `commands/cashcast-weekly.md` in the app, including data per
   bank, MoneyWiz state, the fewest moves with dates (cashcast never moves
   money), card lesson, forecast with suggestions and pivots, and the verdict.
   Lead the private page and chat with **Today** and **Rest of this week**.
   Use the local date of the last update. Keep the task dates, decision and
   next check visible without expanding diagnostics. Check coverage against
   the final task list and each active card. Complete the handoff checks in
   `skills/money-strategy/references/weekly-reports.md`. Refresh the views
   after changes. Keep one current decision per item. Never share an access link.
   Every question and every hand step explains itself (owner rule, 2026-11-22):
   say what the thing is in plain words (for example "a MoneyWiz category is
   the label on a row, such as Housing > Rent, that its reports group by"),
   why it needs the owner, each choice and what it changes, and where to do it.
6. Repair failed collection steps immediately as in 0b. After the Cashcast review,
   handle improvements unrelated to collection (code and logic fixes, PRs, new
   GitHub issues). Approval of the plan alone does not authorize sync.
   Only after explicit approval in chat, run the individual commands for
   the approved apps, `bin/cashcast reminders sync` and
   `bin/cashcast calendar sync`. Check both receipts with
   `bin/cashcast weekly --status`. Keep failed or held changes open.
   Every gap is a bug to fix in this session (owner rule, 2026-12-06): an
   account off its live balance, a stale download, a forecast that disagrees
   with its workbook, a value marked "unknown". Fix each one as soon as
   possible: data gaps by a fresh download and sync, code gaps by a failing
   test, the fix and a merged PR, then rerun the step and refresh the app.
   File a GitHub issue only for a gap that needs the owner. Keep private details in the local review.
   Owner rules of 2026-12-20 (the same list is in `commands/cashcast-weekly.md`):
   reuse tabs that are already open and signed in, and never make the owner sign in
   again; keep all cashcast tabs in one Chrome tab group named "Cashcast" (every tab group
   an agent makes has a clear name); when scripted sign-in loops on a CAPTCHA, do not retry:
   use a Claude in Chrome worker on the owner's personal Chrome as the fallback, and count each page a cloud
   model reads, per service, in the report; check Wise every week through its API; accounts held
   for other people go in `[moneywiz.gift_accounts]` (money moved in is a Gifts expense; they stay
   out of net worth and the investment check); the weekly page is last week's page updated in
   place, with a "What changed since last week" section and an "Improvements made this week"
   section; after recording live balances, list the recorded names and remove duplicates with
   `api record SERVICE --unset NAME` before the strategy runs; record only vested, sellable value
   for a stock plan (never a "potential" or "unvested" value); for earned and spent since a day,
   use `bin/cashcast moneywiz history`.

## Step 0: Introduce

Say this briefly, in your own words:

- **What Cashcast does:** it reads exports from your banks, cards, brokers
  and budgeting apps. It forecasts your cash for the next 15 months, then
  builds a money strategy: which card to use for what, credit targets, how
  much cash to keep, where to invest new money, tax moves, cheaper
  alternatives, and a 5-minute monthly review with dated reminders.
- **Privacy:**
  - Your files stay in `private/` on this computer. Git never tracks that
    folder, and only your user account can read it.
  - The app's code reads your transactions locally. I never open them. I
    only see what the code prints: account and category names, counts,
    monthly totals and the plan.
  - What I see, and what you type here, goes to the AI provider so I can
    reply.
  - The app makes no network calls unless you consent to one (an API with
    your own token, a Google Sheets sync, market data by ticker).
- **What happens next:** check tools → create your user → you add exports →
  import → a few questions → forecast → money strategy. About 15 minutes.
- **Consent:** before I can read any report, you type one command in your
  own terminal. I cannot do that step for you, on purpose.

Ask: "Ready to start?"

## Step 1: Check tools and pick the user

1. Run `bin/cashcast doctor`. The first run builds the engine and takes a
   few minutes; say so before you start it.
2. If a tool is missing, show the fix line it printed. Ask before you
   install anything. Say that setup downloads Rust crates and a few Python
   packages once.
3. Run `bin/cashcast users list`. If there is no user, ask for a short name
   and the province or territory (Canadian residents only), then run
   `bin/cashcast users add NAME --province XX`. If several users exist, ask
   which one and pass `--user NAME` to every later command. The original
   single-user folder is the user `default`; give it a profile with
   `bin/cashcast users adopt --province XX`.
4. Run `bin/cashcast consent list`. Explain `agent:aggregates` (reports) and
   `agent:strategy` (the plan). Ask the user to grant them in their terminal.

## Step 2: Get the exports

Tell the user:

- Put export files in their inbox: `private/users/NAME/inbox/` (or
  `private/inbox/` for the user `default`). Give the full path.
- Wealthsimple exports: every one goes straight into `private/inbox/` (or
  `private/users/<you>/inbox/`), then run `bin/cashcast import`. Move any
  left in `~/Downloads` there first.
- `bin/cashcast connectors show SERVICE` prints how to export from each
  supported service (Scotiabank, TD, RBC, BMO, Tangerine, CIBC, Wise,
  Wealthsimple, Casa, Kraken, PayPal, E*TRADE, MoneyWiz, Google Sheets). Chexy
  and Paysend have no export: their charges show on the card.
- No MoneyWiz? Skip every MoneyWiz line below. cashcast works from the bank and
  card downloads alone: the import, spending, forecast and strategy read them,
  and `weekly` skips its MoneyWiz step. RBC downloads leave out today's
  balance: ask for it and save it under `[balances]` in `cashcast.toml`, with the
  day it was read (`"Name" = "1234.56@YYYY-MM-DD"`).
- MoneyWiz is a mirror of the banks and brokers: every MoneyWiz row may be
  changed, moved or deleted to match them, and hand-typed rows are never
  trusted. Fix the real row; do not keep correction rows.
- MoneyWiz users record only cash by hand. `bin/cashcast moneywiz sync --dry-run`
  previews, and `bin/cashcast moneywiz sync` adds the bank and card rows
  (the owner grants `local:moneywiz` once). A sync first collects exports from
  Downloads and downloads fresh Wise statements when the token and `actions:api` consent are set up
  (`--no-download` skips both). After a sync, re-run `--dry-run`:
  it must show 0 rows to add. Never open the MoneyWiz database
  or `out/moneywiz-fixes.md`. Playbook: `connectors/playbooks/moneywiz.md`.
- "Sync my banks to MoneyWiz", "do the weekly MoneyWiz check": run
  `bin/cashcast moneywiz weekly`. Held accounts are not sent; read their reason,
  then `bin/cashcast moneywiz diagnose` (counts only) to find the cause.
  "Check these rows again": `bin/cashcast moneywiz resync --account NAME --from
  YYYY-MM-DD --to YYYY-MM-DD`, then `moneywiz sync`.
- "How much do I earn?", "my salary net/gross", "income from MoneyWiz": run
  `bin/cashcast moneywiz income` (`--category NAME` for another top-level
  category). Read pay from the account and size table: one large deposit per
  pay day; small rows and round transfers under the same category are not
  pay. For gross, add back tax, CPP, CPP2, EI and payroll RRSP with the rates
  in `knowledge/data/tax_ca_<year>.toml`, and say it is an estimate until a
  pay stub or T4 confirms it.
- "Set budgets", "help me spend less": run `bin/cashcast moneywiz budgets
  --category A,B` with the categories the person picks. Budget only spending
  they choose (no rent, bills, taxes; no food unless asked). Propose the
  rollover targets, check outliers in "Where the money went" with them, and
  set the budgets in MoneyWiz only after they confirm (playbook `set-budgets`).
- "Categorize my transactions" / "rows have no category": run
  the weekly category review in step 2d, including the in-app questions.
- Other formats: CSV from any bank or budgeting app (YNAB, Mint, Monarch,
  Copilot and others), and OFX or QFX downloads ("Quicken" or "Money").
- More history is better: at least 12 months, ideally 24 to 36.
- Export every account you use: chequing, savings and credit cards.
  Broker and crypto exports feed `bin/cashcast holdings`.
- Add the files privacy line.

Always offer both ways: the user exports the files, or approves and you fetch
them. For the second, follow the `fetch-exports` skill in `skills/`:

- `bin/cashcast fetch plan --all` lists each service, its route (API, browser,
  or the user) and its login URL.
- Use Claude in Chrome with the password manager (`request_credentials`, then
  `autofill_credential`). Without it, open the site in the built-in browser
  and ask the user to sign in there. Never type a password or a code.
- Follow the service's playbook `download-*` action. Report only "downloaded"
  or the step that failed.
- `bin/cashcast fetch collect` moves the downloads from `~/Downloads` into the
  inbox without opening them, then run the import or `holdings`.
- The Notion tasks database (decision 0009) holds no finance data, so you may
  create it with the Notion connector under the user's Finances page. Put its
  id in `cashcast.toml` `[notion] tasks_database`. The user still stores the
  integration token in `.env` and grants `cloud:notion`.

Ask the user to say "done" when the files are in place.

## Step 3: Import

Run `bin/cashcast import`. Summarize the report in a few bullets:

- Files read, transactions, date range, unreadable rows, files not read.
- Accounts and their guessed types.
- Pay found, or not found.
- Recurring extra income found.

If the command fails, map the error to one question:

| Error says | Ask | Write to the user's `cashcast.toml` |
|---|---|---|
| `no rate for USD` | The exchange rate to the main currency | `[currencies]` `base` and `rates` |
| `dates match several formats equally` | "Is 03/04/2026 March 4 or April 3?" for that file | `[files."NAME"]` `date_format = "%d/%m/%Y"` or `"%m/%d/%Y"` |
| `need a date column and an amount` | Which column number holds the date, amount and description. The user opens the file, not you. | `[files."NAME"]` `columns = { date = 1, amount = 3, description = 2 }` |
| `no export files` | Check that the files are in the inbox | nothing |
| a note says `most amounts are positive` | "In that file, do purchases show as positive amounts?" | `[files."NAME"]` `invert = true` if yes |

Re-run the import after each fix.

## Step 4: Unreadable rows (only when the report shows some)

Explain: the app can show the first unreadable row so we can find the
problem. That row's text would come to me and to the AI provider. Offer
three options:

1. **Show it to me:** one row only. The user first runs
   `bin/cashcast consent grant agent:raw-row` in their terminal.
2. **You look:** you open the file and tell me the format, for example
   "dates look like 30.09.2026".
3. **Skip:** those rows stay out of the forecast.

Before asking, run `bin/cashcast columns` (needs `agent:aggregates`). It
prints header names and masked cell shapes, never values, and often is
enough to add a parser with a synthetic fixture.

On option 1, run `bin/cashcast first-error`. Then fix it through
`[files."NAME"]` settings: `date_format`, `columns`, `invert` or
`account`. If the fix needs a code change, say so. Never paste the row
into code, tests, issues or notes. Re-run the import.

## Step 5: Questions

Run `bin/cashcast status`. Ask its "Questions to ask" one at a time, in
order. Before each private question, add a privacy line. After each
answer, edit the user's `cashcast.toml` (keep it valid TOML), then re-run
`bin/cashcast status`.

- **accounts:** show the guessed list. Explain the four types:
  - `cash`: bank accounts whose balance is your cash.
  - `card`: credit cards that you pay in full.
  - `other`: wallets and foreign accounts. Their spending counts; their
    balance is not part of your cash.
  - `excluded`: investments. Money moved there counts as invested.

  Write every confirmed type to `[accounts]`, changed or not, so it stops
  being a guess.
- **balances:** the current balance of each cash account listed. Write
  `[balances]` as `"AMOUNT@YYYY-MM-DD"`.
- **pay:** only when none was found. Ask for the schedule, a recent
  payday, and net pay per cheque. Write `[pay]`.
- **extra_income:** list the suggestions from the import report. Names
  like "Deposits #2" are hidden on purpose. The user can open their
  `data/review.md` to see which payee each one is; you never open it. Then either:
  - set `use_suggestions = true` under `[forecast]` to keep them all, or
  - write the kept ones as `[extra_income."NAME"]` with `months` and `amount`.
- **floor:** cash to keep untouched. The default is 3 months of spending.
  Write `[forecast]` `floor`.
- **rent (optional):** a fixed rent or mortgage, if it will differ from
  history. Write `[rent]` `category` and `charged`. When rent is paid by a card
  service a week early (Chexy and similar), also write `paid_ahead_from_day = 20`
  so each rent counts in the month it pays for.
- **spending (optional):** the user's own monthly estimate and the method.
  Write `[forecast]` `baseline` and `method`.

## Step 6: Forecast

Run `bin/cashcast forecast`. Relay in short bullets:

- Total income and expenses over the horizon.
- "Can invest today" and "Forecast to invest by MONTH", as two facts. The
  second depends on the income arriving.
- The lowest month-end cash, and its month.
- The three biggest sensitivities.
- The defaults that were used.
- The formula check result.

Then say where the workbook is: the user's `out/Cashcast.xlsx`. The
light-yellow cells on its Inputs sheet are editable.

If it stops with "The forecast needs these answers first", ask those
questions (step 5) and run it again.

## Step 7: Apple Numbers (optional, macOS)

Offer `bin/cashcast numbers`. It converts the workbook and checks the
values Numbers computes against the model to the cent. If AppleScript is
blocked in your environment (errors such as -1743 or -600), give the user
this command to run themselves: `! bin/cashcast numbers` in Claude Code,
or `bin/cashcast numbers` in Terminal.

## Step 8: Money strategy

1. Fill the profile with the user, one question at a time, with a privacy
   line each: income, RRSP/TFSA/FHSA room, goals, the cards they hold (ids
   from `knowledge/data/credit_cards.toml`), limits and statement close days,
   bank packages, rent and the service used to pay it.
2. Run `bin/cashcast strategy`. Relay: the net yearly cash back, the "where to
   pay" table, the rent rule, the reserve and invest order, the top
   alternative, and that this is not licensed advice.
3. Run `bin/cashcast reminders preview`. Ask the user to run, in Terminal,
   `bin/cashcast consent grant local:reminders` once (task titles hold
   amounts and may sync to iCloud), then `bin/cashcast reminders sync`. It
   writes the dated tasks to their own Reminders list and touches no other list.
   For the Calendar too, follow the `apple-sync` skill in `skills/`
   (`bin/cashcast calendar preview`, then the owner runs `calendar sync`).
4. Monthly: `bin/cashcast review` (the `monthly-review` skill in `skills/`).
   Bank and card setting changes: `bin/cashcast changes` and the `bank-change`
   skill. Where new money goes: `bin/cashcast optimize` and the
   `optimize-stocks` skill. Ranked investment moves with evidence:
   `bin/cashcast invest-plan`; to question or override one, the
   `invest-challenge` skill. A whole-portfolio question ("best long-term
   strategy", "how much crypto"): read `invest-plan`, `holdings` and
   `strategy --section tax`, then compare a few options that differ in
   crypto cap and stock share. Price a sale's capital gain together with a
   same-year RRSP deduction, because the deduction can keep the gain in a
   lower bracket. For a newcomer, the cost base is the market value on the
   residency date. Ask before setting `[invest] crypto_max` or
   `target_equity` (it needs a `target_reason`). An Amazon item that never arrived ("get my
   refund", "item missing"): the `refund` skill (a free replacement or a
   refund, never a second order). Today's rates and inflation from the Bank of
   Canada, checked against the plan's assumptions ("are your numbers still
   current?"): `bin/cashcast knowledge refresh`. Charges the user did not expect (duplicate
   subscriptions, new or pricier charges): `bin/cashcast charges`; one
   merchant on every account: `bin/cashcast charges find WORD`. Groceries
   ("order groceries", "where is X cheapest delivered", "how much did I spend
   on groceries"): the `grocery-cart` skill (`bin/cashcast grocery compare
   --items a,b`, `grocery orders`; carts in the user's Chrome, they check
   out). Buying anything else ("find the best X", "what size should I get"):
   the `purchase` skill (3-5 options, one options page, the card to pay with
   from `cards now`).
5. Notion: if the user kept finance pages in Notion, follow the `notion-import`
   skill in `skills/`. They export the pages themselves and run
   `bin/cashcast notion import`, offline. Never fetch the pages through a
   connector, and never open their `docs/` folder.

## Step 9: Wrap up

- **The main view:** ask the user to run `bin/cashcast` in Terminal (it
  starts the web app in the background) and open the printed link. Plan
  ahead, the forecast, every strategy view and the Actions view live there,
  on this computer only.
- **Every action:** `bin/cashcast actions` lists each command with its
  arguments (`--json` for agents); the web app's Actions view runs the same
  list. Settings: `bin/cashcast config`, `bin/cashcast config set KEY VALUE`.
- **Where things are:** settings in the user's `cashcast.toml` and
  `profile.toml`, outputs in their `out/` folder (`strategy.md`, the workbook).
- **To refresh later:** `bin/cashcast fetch plan` shows what is stale; add new
  exports to the inbox (or let the agent fetch them), then run
  `/cashcast-start` again, or `bin/cashcast import && bin/cashcast review`.
- **To delete one person's data:** remove their folder
  (`rm -rf private/users/NAME`); everything: `rm -rf private`.

## If something breaks

Quote the exact error line from the command. Do not guess. Do not read data
files to debug. If the fix needs code, describe the problem without any of
the user's values.
