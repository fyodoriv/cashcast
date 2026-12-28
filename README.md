# cashcast

A private financial assistant for people in Canada. It reads exports from
your bank, card, broker and budgeting apps, on your computer only, and
plans your cash, cards, credit, tax and spending.

Your data never leaves your computer unless you say yes.

For anyone in Canada who uses a coding agent such as
[Claude Code](https://claude.com/claude-code). Several people can share one
copy; each person's data stays in their own folder.

**Start with Claude Code (one step):** open Claude Code (or Codex) and say:

```text
Install or update cashcast on this machine by following https://github.com/fyodoriv/cashcast/blob/HEAD/INSTALL.md (it updates an existing clone). Ask whether I only use cashcast or also contribute to it. Run `scripts/setup.sh` from the checkout as the guide directs. Then run `scripts/doctor.sh` and fix every failing line with me. Audit the money skills and commands already on this machine against cashcast's and propose adopt or merge for each one. From now on, extend cashcast instead of building local copies. Then start cashcast for the first time with `/cashcast` and walk me through what it needs from me. At the end, list anything that could work better and offer an issue or PR for each.
```

The agent explains the plan, asks one round of questions (use or contribute,
who uses this copy), installs, runs the doctor, and starts the app with you.
Or set it up in one line (safe to run again; it ends with the doctor):

```bash
[ -d ~/apps/cashcast ] || git clone https://github.com/fyodoriv/cashcast.git ~/apps/cashcast; cd ~/apps/cashcast && git pull --ff-only && scripts/setup.sh && scripts/doctor.sh
```

Then add a person and open the plan:

```bash
bin/cashcast users add alex --province ON         # one folder per person
bin/cashcast web                                  # open the printed link: your plan, on this computer only
```

The setup installs what is missing (Rust, jq, yq, Node, pnpm) with Homebrew;
if Homebrew itself is missing, it prints the one line to install it. Later
runs of `cashcast` update a clean checkout and rebuild the engine and the
web app when they changed. CI runs `scripts/fresh-mac.sh` in a fresh HOME on a Mac
nightly at 03:20 Toronto time, after pushes to `main`, and on manual dispatch.
Pull requests run on Linux.
For a guided first run, start your coding agent here (for
example `claude`) and type `/cashcast-start`; it asks only what the app cannot find.

Docs map: [docs/README.md](docs/README.md). Contributing: [CONTRIBUTING.md](CONTRIBUTING.md).

## Use cases

- Watch one number, your net total, grow, and see which move raises it most inside the limits you set.
- See whether your cash covers the next 15 months, and what you can invest.
- Pick the right card for each purchase, and pay each card down on time.
- Decide where new money goes: FHSA, RRSP, TFSA or non-registered.
- Get honest investment moves you can argue with: gain ranges with sources, risk and cost, "do nothing" ranked beside them, and your own overrides respected.
- Do a 5-minute monthly review and get dated tasks in Apple Reminders.
- Get groceries from the cheapest full basket: Claude reads 5+ stores in your Chrome, totals each with its fees and promos, and fills the carts; you check out. Ask "order groceries".
- Buy anything else well: 3-5 checked options on one page, with the card that pays the most cash back. Ask "find the best X".

## Features

From your exports, cashcast works out:

- **Net total, the main number:** everything you have (cash, Wise, investments,
  crypto) minus everything you owe (cards, loans), its trend over 30 and 365
  days, and every option ranked by what it adds a year. Options that break
  your `[boundaries]` (no burnout, a cash floor, risk, debt) show as refused,
  with the reason.
- **Forecast:** your cash for the next 15 months. The web app's Forecast view charts the next 12 with an 80 % range and the backtest accuracy.
- **Where to pay:** which card to use for each kind of spending.
- **Credit:** what each card should report, and when to pay it down.
- **Cash:** how much cash to keep and where new money goes (FHSA, RRSP, TFSA).
- **Tax:** your rates and the moves that cut tax.
- **[Relocation](docs/relocation.md)** compares monthly savings on one remote salary across six Canadian cities, Canada, the UK and Australia. Save your own rent and spending estimates for each destination city. Refresh other prices on demand.
- **Investment moves:** fees, account placement, idle cash, room, tax-loss harvesting and employer-stock concentration, ranked against "do nothing". Each gain is a range with its evidence; no stock picks or timing. You can challenge or override any move.
- **Spending:** where the money goes, and cheaper alternatives.
- **Spending checkup:** is last month more than usual, do you spend more than you earn, and how much interest and fees you paid, with APR in plain words (`bin/cashcast spending`).
- **Review:** a 5-minute monthly review, with dated tasks in your own Apple
  Reminders list.
- **Groceries:** a local price database of every store price Claude reads (best pack per 100 g/ml, organic within your premium, a substitute), each store's total with delivery, service fees and promos (full baskets first), and your grocery spend per month from the orders you log (`bin/cashcast grocery`, skill `grocery-cart`).
- **Purchases:** 3-5 real options from shops that deliver to you, one options page, and the card to pay with (skill `purchase`).

**The web app** is the main view. **Home** shows your net total first (its trend, its parts and the best next
step inside your boundaries), then the four numbers that matter,
the cash ahead and what to do next. **Forecast** brings together monthly cash,
net worth and the amount available to invest on one chart. Use **Plan ahead**
there to test spending changes and one-off costs. Scenarios leave the
report unchanged. The same view includes **Investment strategy**. Find
**Holdings** under **Records**. Other views include Net total,
Monthly review, Where to pay, Credit,
Cash & investing, Tax, [Relocation](docs/relocation.md), Payments, Budget, Alternatives, Documents (your notes,
for example moved from Notion), Bank sync (collect fresh exports, see every bank and card row MoneyWiz lacks, then send them with one confirmed click; you record only cash), Groceries (compare stores for the items you type, spend per month, store fees, your grocery rules), Categories (each MoneyWiz category beside its cashcast match; pick changes, preview, apply with a backup, undo), Fix categories (every MoneyWiz row that needs a category decision, one pick each, applied in one confirmed batch with a backup), Weekly report (the Sunday report from your data: the weekly sync status first, then today, the rest of the week, MoneyWiz, cards, forecast, investments and open items, with a week picker and a print or save as PDF page) and Strategy report (the strategy sections and your saved investment plan, warnings kept visible), at `#/weekly` and `#/strategy`, Citizenship test (a timed 20-question mock test, practice by topic with reasons, and the questions you missed; public study facts only), Holdings, Services, Knowledge, Privacy and Actions (every command, with a form; hard-to-undo ones ask to confirm). Each person in the household picks themselves in the
sidebar. On a phone, the main views sit in a bottom tab bar and the rest under
More. Design notes and sources: [`docs/design.md`](docs/design.md).

<!-- proof:start -->
## Proof

Each claim, why it should hold, and what real use shows. Results come from
content-free usage events each real run writes on its own machine
(command, ok or error, time, counts). Each machine shows as a salted hash.
No aggregate leaves a machine yet; until one is added here, a row says so.

| Claim | Theory | Metric | Result | Source |
|---|---|---|---|---|
| Real runs finish without an error. | A tool people trust is one whose real runs succeed (DORA change-failure rate, Forsgren et al. 2018). | Share of real `bin/cashcast` runs with result ok (`cashcast-engine proof field`) | not measured yet (field recording on since 2026-10-18) | not measured yet (field recording on since 2026-10-18) |
| Errors are rare in real use. | Each caught error is logged with the story it breaks, so the rate is countable. | Logged errors per 100 real runs (`cashcast-engine proof field`) | not measured yet (field recording on since 2026-10-18) | not measured yet (field recording on since 2026-10-18) |
| A run takes seconds, not a session. | Fast answers get used; slow ones get skipped. | Median real run time (median of each machine's median) (`cashcast-engine proof field`) | not measured yet (field recording on since 2026-10-18) | not measured yet (field recording on since 2026-10-18) |
| Tasks stay done everywhere. | A tick in Reminders, Calendar or Notion closes the task in the others, so you tick once. | Tasks ticked in one place and closed by `sync all` (`cashcast-engine proof field`) | not measured yet (field recording on since 2026-10-18) | not measured yet (field recording on since 2026-10-18) |
| You record only cash in MoneyWiz. | Rows cashcast adds are rows you do not type. | Bank and card rows `moneywiz sync` added (`cashcast-engine proof field`) | not measured yet (field recording on since 2026-10-18) | not measured yet (field recording on since 2026-10-18) |
| Spending forecasts get better. | The monthly review compares each prediction with what you spent; a miss is more than 15 % off. | Share of scored months the forecast missed (`bin/cashcast review`) (`cashcast-engine proof field`) | not measured yet | not measured yet: task [`proof-real-use-outcomes`](https://github.com/fyodoriv/cashcast/issues?q=is%3Aissue+proof-real-use-outcomes) |
| Card picks earn more cash back. | The cash-back plan routes each kind of spending to the best card; one card for everything is the baseline. | Net cash back of the plan vs. your best single card, on your real spending (`bin/cashcast strategy`) (`cashcast-engine proof field`) | not measured yet | not measured yet: task [`proof-real-use-outcomes`](https://github.com/fyodoriv/cashcast/issues?q=is%3Aissue+proof-real-use-outcomes) |

**Engineering health** (not proof of outcomes; local run, 2026-10-26, macOS arm64): 759 tests, 33 leak-canary test files, 179 sourced facts (0 stale files), median e2e step 29 s. `engine/target/release/cashcast-engine proof measure` refreshes it.

Gate steps that passed, per day (local runs on macOS arm64; cached steps left out):

```mermaid
xychart-beta
  title "Gate steps passed (%)"
  x-axis ["10-19", "10-22", "10-25", "10-26"]
  y-axis "%" 0 --> 100
  bar [96.3, 100, 94.4, 98.6]
```
<!-- proof:end -->

## What it reads

Put exports in `private/users/<you>/inbox/`. `bin/cashcast connectors show <service>`
prints how to export from each one.

| Service | What | How |
|---|---|---|
| Scotiabank, TD | chequing and cards | CSV (both layouts), OFX/QFX; PDF statements for older months (needs `pdftotext`: `brew install poppler`) |
| RBC, BMO, Tangerine | chequing and cards | CSV (`rbc-csv`; BMO and Tangerine read as `generic-csv`), OFX/QFX. No MoneyWiz needed: the downloads are the record (US-37) |
| E*TRADE stock plan | the plan's cash (sales, wires, fees, dividends) and its closing cash per statement | PDF client statements (`etrade-stockplan-pdf`), for `moneywiz sync` and `coverage` only |
| Sun Life group plan | units per fund on each half-year statement | PDF statements (`sunlife-statement-pdf`): they check MoneyWiz's units (`moneywiz diagnose`) and cover older rows (`coverage`) |
| Scotia Smart Investor (TFSA, GICs, funds) | the market value on each year-end statement | PDF statements (`scotiabank-ssi-pdf`): the closing value is the balance, and `coverage` counts MoneyWiz's rows up to it when they agree |
| Wealthsimple | chequing, card, investments, crypto | monthly statement CSV, activity export (old and 2026 columns) |
| Wise | multi-currency account | statement CSV, or the API |
| PayPal | activity | activity CSV, API balances |
| Kraken | crypto ledger | ledger CSV, or the API export |
| Casa | crypto vault | Accounting CSV (Reports → Accounting CSV, one year per file) |
| E\*TRADE | brokerage, stock plan (RSU/ESPP) | transactions CSV, Benefit History .xlsx (vests, ESPP buys) + Gains & Losses .xlsx (sales), API balances |
| Sun Life | workplace group RRSP (and TFSA, DPSP, pension) | transaction history CSV or .xlsx (layout estimated: Date, Transaction type, Fund name, Units, Unit price, Amount) |
| MoneyWiz | everything it tracks; cashcast also adds the bank and card rows to it | its database (read from a copy), or a CSV |
| Google Sheets | your own sheets | CSV download, or the API |
| Chexy, Paysend | rent by card, transfers | no export: charges show on your card |
| Any bank or app | YNAB, Mint, Monarch… | CSV with or without a header, OFX/QFX |

## Privacy model

- Each person's data lives in `private/users/<name>/` (mode 700).
- Git never tracks `private/`: the `.gitignore` is an allowlist.
- The engine (`engine/`, Rust) is the only code that reads raw transactions.
  Everything it prints holds names, counts, dates and totals.
- **Consent gate:** a person at a terminal sees every report. An AI agent sees
  a report only after the owner grants a scope, by typing it at a real
  terminal; an agent cannot type there. Run `bin/cashcast consent list` to see
  every scope (agent reports, Sheets, Reminders, market data, browser actions)
  and what it shares with whom.
- No network calls except the ones you consent to: API downloads with your
  own tokens, sync to your Google Sheet, market data by ticker symbol, and
  opt-in anonymous usage counts (`bin/cashcast telemetry`, consent `net:usage-counts`).
- Agents never move money. Transfers, trades and payments become reminders
  for you. Setting changes need your yes in chat first.

Full detail: [docs/privacy.md](docs/privacy.md).

## Commands

| Command | What it does |
|---|---|
| `bin/cashcast` (or `cashcast` after `scripts/setup.sh`) | One command: first fast-forwards a clean checkout to the latest `origin/main` (at most once an hour; never with local changes or commits; off with `CASHCAST_AUTO_UPDATE=0`), then sets up what is missing, starts the web app in the background (or reuses it), reads new exports, and prints your net total and its trend first, then what is coming up, what it needs from you and the next step. `bin/cashcast stop` stops the web app |
| `bin/cashcast weekly --status [--json]` | The status of the latest weekly sync, read from your data: one line ("Weekly sync: finished" only when every check passes, else "not finished, N of M checks pass") and one row per check with its value against its target, when it was measured and the next step. A value that cannot be read says unknown, never pass. The Weekly view shows the same status first (`GET /api/weekly`, field `status`). The first weekly run of a week stores each value (`data/weekly-baseline.json`) so the view shows the start of the week beside now |
| `bin/cashcast weekly [--after-fetch] [--dry-run] [--sync] [--balance ID=AMOUNT ...]` | The weekly timeline shows active checks, finished results and remaining questions. Open **Payment checks** for automatic bank checks and a local Reminders and Calendar preview. Missing bank evidence stays on hold. MoneyWiz balance adjustments stay in account balances and never count as purchases. **Pay or transfer now** opens only after payment checks pass. Transfer estimates stay separate. It separates statement bills, optional card targets and transfers. You get a decision and reason per account. **Fix categories** shows the merchant from the matched bank file alongside each suggested label. If the name is missing, check the original purchase. A possible payment processor match stays unconfirmed. Preview your choices before applying them to MoneyWiz. Open finished sections from the timeline. Missing payment details keep instructions hidden. In an attended `/cashcast-weekly` session with browser consent and your approval, Cashcast opens all pending sign-ins together as tabs of that one kept window on Mac. Sign in in any order. The agent checks each ready tab independently. After site checks, use `--after-fetch` to skip repeat browser downloads. Cashcast prints each command name and exit code to stderr. Freshness checks and today’s verified balances still apply. The Sunday session in one run (or `/cashcast-weekly` in Claude, [command](commands/cashcast-weekly.md): the 7 results, then one results page; on the last Sunday of a month the reminder reads "Monthly cashcast session (full month)" and `/cashcast-monthly`, [command](commands/cashcast-monthly.md), adds the full-month sync to 100 %): fetch plan, the forecast (it imports first), MoneyWiz, transfers, `cards now`, `cards missed`, `charges`, holdings, `optimize` and `invest-plan` (both only when the forecast ran and no month dips below the cash floor), `tasks resolve` and `sync status` (`sync all` only with `--sync`, once you confirm the week's direction). Then the overlaps (two tasks asking for the same work, or a task the weekly run already does), this week's money moves and other things for you, and your `[weekly] notes`. A "Not up to date" list names what still needs a refresh: exports whose newest row and newest download are both older than `fetch.stale_days` (an account with no activity since a recent download is current), MoneyWiz accounts behind their bank or with no MoneyWiz account, a forecast `start_month` pinned before this month, and a `[window] last_month` that ends the history before last month (the week is done when it is empty). Transfers need the balances read today (`--balance`: all go to `transfers`, the card ids also to `cards now`); without them that step says so. Saves `out/weekly.html` and prints the link to open the Weekly view of the web app; it writes no new standalone Sunday file (`weekly.standalone_file` is off by default; `config set weekly.standalone_file true` brings it back; files written earlier stay). A step that fails says why; the rest still run, and the command still exits 0 (the page ends with "Steps that stopped"). A real run writes MoneyWiz and the task list; Reminders, Calendar and Notion only with `--sync`; `--dry-run` changes none of them |
| `bin/cashcast actions [--json]` | Every action with its arguments; the web app's Actions view and agents (`cashcast actions --json`) run the same list |
| `bin/cashcast config` / `config set KEY VALUE` | The settings (web port, autostart, refresh, live rates, net total line, tasks shown, stale-export days, Downloads folder), each with its source; overrides go to `private/settings.toml` |
| `bin/cashcast web [--port N] [--open-categories or --open-weekly-orca]` | On Mac, `--open-weekly-orca` opens the interactive Weekly timeline in a new local Orca tab. Choose Monthly review for the month-end timeline. Run the local web app. On Mac, `--open-categories` opens Fix categories in your browser and keeps the private link off the terminal. Elsewhere, open the link printed in your terminal and select Fix categories. |
| `bin/cashcast doctor` | Checks tools, builds the engine, checks users, knowledge and connectors |
| `bin/cashcast update` | Checks for a new version now and fast-forwards a clean checkout |
| `bin/cashcast users add NAME --province XX` | Adds a person (Canadian provinces and territories only) |
| `bin/cashcast [--user NAME] import` | Reads the inbox and prints the import report |
| `bin/cashcast status` / `forecast` / `numbers` | The cash forecast: questions, workbook, Apple Numbers copy |
| `bin/cashcast backtest` | The last saved forecast vs the months imported since, and a rolling backtest per line |
| `bin/cashcast strategy [--market]` | The full money strategy → `out/strategy.md` |
| `bin/cashcast net-total` | Your net total (all you have minus all you owe), its trend, its parts, and every option ranked by its effect a year; options outside your `[boundaries]` are refused with the reason. Saves one trend point a day to `data/net-total-history.json`. Needs `agent:strategy` for agents |
| `bin/cashcast review` | The monthly review with dated tasks |
| `bin/cashcast budget` / `tax` / `invest` / `payments` / `alternatives` | One strategy section. `payments` also lists recurring payments ("Payments #n": cadence, usual charge, cost a year); your private `data/review.md` says which payee each one is |
| `bin/cashcast notion import EXPORT.zip [--delete-source]` | Moves your Notion finance pages (a "Markdown & CSV" export) into your private Documents, offline; read them in the web app |
| `bin/cashcast paperwork [steps | show | presence | doctor | sources ...]` | Citizenship steps, your presence day count and official sources, sealed on this Mac; private values only in Terminal (how-to: [docs/paperwork.md](docs/paperwork.md)) |
| `bin/cashcast citizenship [status | questions | answers | put FILE | report ...]` | The guided citizenship application: what is missing, judges, sealed proofs and a local evidence page |
| `bin/cashcast moneywiz sync [--dry-run] [--resend]` | Collects new exports from Downloads, adds the missing bank and card rows to MoneyWiz (and the cash rows of mapped investment accounts, listing their missing broker trades for `moneywiz edit --fixes`), corrects wrong amounts and balances, and lists rows that still need a category; you record only cash. Never adds back a row you deleted in MoneyWiz (`--resend` does) and lists conflicts instead of guessing ([playbook](connectors/playbooks/moneywiz.md)) |
| `bin/cashcast moneywiz status` | MoneyWiz accounts, balances, their "Net worth" and "Archived" flags, and the export each one follows |
| `bin/cashcast moneywiz weekly` | The weekly sync: the same as `moneywiz sync`, plus the exports older than `fetch.stale_days` (default 35; crypto-only services such as Kraken and Casa: `fetch.crypto_stale_days`, default 31; services in `fetch.monthly`: 35) to download. Accounts whose plan looks wrong are held, not sent. Every bank row's status and check dates are saved, and the Bank sync view shows them with the sync history |
| `bin/cashcast moneywiz resync [--account NAME] [--from D] [--to D]` | Asks the next sync to check that range again and to send again rows you deleted in MoneyWiz there |
| `bin/cashcast moneywiz categorize [--dry-run] [--check] [--list]` | A category for synced rows that have none, learned from your own categorized rows; writes an edits file for `moneywiz edit` (counts only; `--list` shows the suggestion and available bank description on your screen only. Possible PayPal matches and earlier labels for .com/bill domains are clues for review only) |
| `bin/cashcast moneywiz diagnose` | Why a sync plan looks wrong, in counts only: fix sizes, duplicate export rows, reconcile rows, where rows to add may already be, and the balance over time against the bank |
| `bin/cashcast moneywiz income [--category NAME]` | Money in under one MoneyWiz category (default `Employer`) per month and per subcategory for 24 months, a 12-month summary, and where the rows sit (account, row type, size): pay cheques stand apart from transfers or interest filed under the same category. Totals only, no payees |
| `bin/cashcast moneywiz budgets --check` | Each budget set in MoneyWiz against the rows: amount, rollover, ticked categories, linked accounts, this period's spend in the budget's accounts and in all accounts. Names an account the budget does not count, a subcategory that is not ticked, and a ticked empty copy of a category. Read-only; totals and names only. |
| `bin/cashcast moneywiz budgets [--category A,B] [--cut N]` | Spend per top-level MoneyWiz category over the last 12 full months (per month, typical month, biggest month, months with spend, top subcategories) and a monthly rollover budget N% below it (default 15), rounded to an easy number. Rollover carries what is left into next month, so rare big costs such as trips fit. Read-only; set the budgets in MoneyWiz (File > New Expense Budget). Totals only, no payees |
| `bin/cashcast moneywiz history [--since DAY] [--by year\|month] [--large N] [--check]` | How much you earned and spent per year or month since a start day (default: `[moneywiz] since`, else the earliest MoneyWiz row), in one currency, from the MoneyWiz rows. Earned splits into salary, employer investments (stock plan vests, pension), interest and dividends, other; spent by top-level category; a refund lowers its category. Never counted: transfers and plain row pairs that are one move between your accounts (also across currencies and banks, up to 3 days apart), corrections, investment buys and sells, accounts in `[moneywiz.not_tracked]`. Each row converts at the Bank of Canada rate of its own day, else the sourced month in `knowledge/data/fx_monthly.toml`; a currency with no rate is listed apart. Each period says "bank-backed" or "has hand entries (N)". Ends with a table of why MoneyWiz's Reports tab can differ. Rows in a debt or loan category (money lent, repaid or taken; a whole word such as Debt, Loans or Borrowed, so "Valentine" and "Calendar" do not match) are kept apart in a "Lent and repaid" table, outside earned and spent. `--check` lists the anomalies instead, as groups with a count and a per-year split and never an amount: wrong-kind rows, rows with no category, refunds still in an income category, moves between your accounts that look like income or spending, outlier months and rows (a bank-backed row from a payee that usually has that category is explained), loans, accounts left out of net worth (an account declared not in use, or with no row for 180 days, is explained and keeps counting), and hand entries; counts per reason print too ([rules](docs/moneywiz-outliers.md)). Each group reads "explained" or "needs a decision"; the last line is `N items need a decision`. The rows themselves go only to the web app (owner token) Totals only; `--large 5000` also lists rows of that size (date, account, category, amount; owner-only, needs `agent:strategy` when an agent runs it) |
| `bin/cashcast moneywiz transfers` and `moneywiz leave-transfer --pair "A / B" [--undo]` | The own-account transfer pairs the statistics check cannot settle: pair, months, row counts and the reason (never a row, an amount or bank text; the rows are on the web app's Fix categories page, "Transfers to check"). `leave-transfer` saves "leave it as it is" in `[statistics.accepted]` of `cashcast.toml` (the check then counts one pair less; a new row or month brings it back); `--undo` takes it back. It never changes MoneyWiz |
| `bin/cashcast moneywiz coverage` | The share of your MoneyWiz rows (not cash) that the exports in the inbox would add (buy and sell rows count when a broker trade pairs with them; a transfer from an account with no export counts when its other side matches a bank row), per account, with what to download or link for each gap; with `[moneywiz] since`, the share from that day on and each account's gap (days to download, rows to add); counts only |
| `bin/cashcast moneywiz edit [--dry-run] [--fixes] [--account NAME --archived yes\|no --net-worth yes\|no] [--accounts-file FILE]` | Changes existing MoneyWiz rows (amount, category, payee, memo), opening balances, archived accounts, each account's "Include in Net Worth" flag (many at once with `--accounts-file`) and categories in place through MoneyWiz's Core Data model; tested on a copy first, with a backup ([playbook](connectors/playbooks/moneywiz.md#edit-in-place)) |
| `bin/cashcast moneywiz categories [list\|suggest\|new\|migrate\|rollback] [--dry-run] [--yes] [--ops JSON]` | Your MoneyWiz category tree with types and row counts; suggested changes as a migration file you review; applied in order and undone with `rollback`, each tested on a copy with a backup. A live `migrate` or `rollback` needs `--yes`; the web app's Categories view does the same with a confirm ([playbook](connectors/playbooks/moneywiz.md#manage-categories)) |
| `bin/cashcast moneywiz probe [--ui]` | Which ways in this MoneyWiz offers for editing rows and categories; reads the app, never the ledger. `--transfers` instead reads how MoneyWiz stores the transfers it holds in two currencies: counts and column patterns only, no amount, date, payee or account name |
| `bin/cashcast holdings` | Investments and crypto: positions, adjusted cost base, gains by year. Coins sent outside the files count as held; set `[ledger] sent_out_is_gone = true` when you hold crypto only where the files show it; `[ledger.held] BTC = 1.0` ends a holding at the number read on the site (its cost scales with it) |
| `bin/cashcast rrsp` | Compare payroll and other RRSP contributions with your CRA limit. [Overlapping Sun Life histories](connectors/playbooks/sunlife.md#check-rrsp-contributions) count once when the same fund purchases have updated payroll labels. The report shows room left, the $2,000 buffer, and when your payroll pace reaches the limit. Set `[room] rrsp` and `rrsp_limit_year` from CRA My Account; a reminder asks you to lower the payroll rate before you go over |
| `bin/cashcast reminders preview` / `sync` | Dated tasks → your own Apple Reminders list |
| `bin/cashcast calendar preview` / `sync` | Dated deadlines → your own Apple Calendar, as all-day events with an alert; re-runs update and remove only its own events |
| `bin/cashcast sync all` / `status` / `install` / `uninstall` | Parses new exports in the inbox first (so the RRSP check needs no routine reminder), then keeps Reminders, Calendar and your Notion tasks database in step (each writes only what changed): a task ticked done in any of them is done everywhere, and tasks that left the plan leave all three (at most 10 removals a run; more are held until you check the plan and run `sync all --allow-removals`). A tick holds until 30 days after the task's due date (or the tick), so next year's deadline comes back. Weekly and monthly tasks fold into one "Weekly cashcast session" reminder on Sunday whose notes list them (setting `reminders.weekly`: another weekday, or `off`); yearly and one-time tasks stay separate. `install` runs `sync all` every hour (a LaunchAgent); `status` shows drift. Notion gets titles without amounts only ([decision 0009](docs/decisions/0009-notion-tasks-database.md)) |
| (agent skill) | An Amazon.ca item from your order never arrived: an agent asks Amazon in your browser for a free replacement or a refund, with your yes before Submit, and never orders it again ([skill](skills/refund/SKILL.md)) |
| `bin/cashcast changes` / `changes show ID` / `changes done ID` | Bank and card settings the strategy asks you to change (a package switch, a product change), with the sign-in page and steps; an agent does them in your browser with your yes ([skill](skills/bank-change/SKILL.md)) |
| `bin/cashcast tasks` / `tasks --json` / `tasks resolve` / `tasks verdict ID pass\|fail --reason "..."` | Your open finance tasks, each with who does it: cashcast itself (`auto`), an agent from evidence (`agent`: confirm, check, ensure, research), an agent in your browser with your yes (`browser`), or you (`you`: it moves money, needs your sign-in, or is your decision). `resolve` resolves the `auto` tasks due this week (the monthly review), marks them done, lists the agent checks, and prints a `BLOCKED` list with the next step for every other task. `verdict` records an agent check: a pass closes it, a fail keeps it open, and the reason may hold no amount or score. Checks use your imported exports first; with `--source browser` (needs `consent grant agent:browser-read`, 35 days: one grant a month covers the Sunday runs, and `weekly` warns under "Bank site access" a week before it ends) the agent read the site after you signed in. In an agent, `/cashcast-tasks` also works each check, type `/cashcast-tasks` ([command](commands/cashcast-tasks.md)) |
| `bin/cashcast invest-plan` | Ranked investment moves, each with a yearly gain range, why, evidence (source, date, confidence), risk, cost and a "do nothing" comparison. Shows your whole mix (stocks, bonds, cash, crypto, gold) and checks crypto against your `crypto_max`. In an RRSP it weighs a US-listed fund (no 15% US dividend withholding) against the cost to convert to USD. No stock picks or timing. Question one with the `invest-challenge` skill; override one in `[[invest.overrides]]` with a reason ([rules](docs/decisions/0013-honest-investment-recommender.md)) |
| `bin/cashcast optimize [--input FILE]` | Where new money goes to reach your own target weights, per account (TFSA, RRSP, FHSA, non-registered); buys only unless you allow sales ([how](docs/optimize.md)) |
| `bin/cashcast cards now [--balance CARD=AMOUNT ...]` | Which card to use right now for each kind of spending, from your imported card rows: the cap used since each card's reset (`cap_reset = "MM-DD"` on the card), the cap left and its reset date, the rent charges counted against `rent_max`, and the credit left. A cap shared with rent is saved for the rent charges still left when rent loses more without it ("cap saved for rent") (balances from `--balance` or ones recorded under the card's id). Names pending product changes and stale rows. When a card's own rent rate starts on a date (`rent_rate_from` in the catalog; Scotia Momentum: 1% on rent from Oct 22, 2026), rent posted before it still counts toward the cap of its `codes_as` category. Needs `agent:strategy` for agents |
| `bin/cashcast cards missed [--since YYYY-MM-DD]` | Charges that went on a card earning less than the best card for their category (default: the last 7 days): per card used and category, the better card, the count, the spend and the cash back missed. Totals only, never one charge. Reads MoneyWiz rows (matched through `[moneywiz.accounts]`) once the sync wrote them, else the imported exports; rates and caps are today's. Needs `agent:strategy` for agents |
| `bin/cashcast cards bills` | Each recurring bill or subscription (active series from `charges`), the card that pays it now and the card that earns the most on it today (category, rate, cap left), with the cash back a year a switch adds and where to change the card on file. Billers that take no card or charge a fee for one (rent through Chexy, CRA, most utilities; `card` in `knowledge/data/merchants.toml`) are listed under "Do not switch"; bills paid from a bank account under "Check first". Ends with one one-time `[[tasks]]` block per switch: once you confirm, add them to `profile.toml` and `sync all` puts them in Reminders (`skills/bill-cards`). Never changes a payment method. Needs `agent:strategy` for agents |
| `bin/cashcast spending` | Spending checkup: categories above 125% of their usual month, income vs spending over 12 months, interest and fees paid, and APR explained. Points to `charges` for single surprise charges. Needs `agent:strategy` for agents |
| `bin/cashcast grocery [items \| show ITEM \| best ITEM \| stale \| compare \| save \| fee STORE \| fees \| order STORE \| orders \| prefs \| import]` | Grocery prices in a local database (`data/groceries.sqlite`, mode 600): `save --file rows.json` stores the prices Claude reads on store pages; `best ITEM` names the best pack per store by price per 100 g/ml (organic wins within `organic_premium`, default 0.75) and a substitute; `stale --items a,b` lists items with no price in `fresh_days` (default 3); `compare --items a,b` totals each store (items − promo + delivery + service; free delivery and a promo count only for a full basket), full baskets first; `fee STORE --delivery N [--free-over N] [--service N] [--pct-off N --max-off N --min-order N]` saves a store's fee rule; `order STORE --total N` logs a checkout and `orders` shows spend per month (needs `agent:strategy` for agents); `prefs` prints `[groceries]` from `profile.toml`; `import --from OLD.sqlite` copies an older database (sidequest's) and leaves it unchanged |
| `bin/cashcast jobs compare [--role R] [--level L] [--home ID\|market] [--rent N] [--spending N] [--rent-away N] [--fx N] [--filing single\|joint]` / `jobs compare --pay N --city C [--salary-only]` | What a job in another city would save you a year after tax and living costs: a range, the break-even pay, work permit facts and sources. Pay and permit facts come from [careerbrew](https://github.com/fyodoriv/careerbrew); `--pay` compares one offer without it. Your own job is `[job]` in `profile.toml` (`city`, `role`, `level`, `cash_after_tax`, `retirement`; pay is `income.employment`, or `pay` in `[job]` when your take-home pay counts stock). It uses `rent.monthly` and `goals.monthly_spending` and needs `agent:strategy` for agents |
| `bin/cashcast charges [find WORD]` | Charges you may not expect, on every account in the inbox: duplicate subscriptions (one merchant billing from two series, for example two Claude plans on two cards, under any billing name in `knowledge/data/merchants.toml`), recurring charges that started in the last 60 days, price rises over 10 % on a steady price, and charges after a pause. A copy of one charge in two files (a bank export and MoneyWiz) is not a duplicate. `charges find anthropic` lists every charge series of that merchant per account: cadence, usual amount, count, first and last date, active or stopped. Names merchants and amounts: needs `agent:strategy` for agents |
| `bin/cashcast transfers --balance ID=AMOUNT ...` | From the balances an agent read on your bank sites, the e-Transfers that bring each bank to its keep amount plus a small safety margin (`[transfers] buffer`, default 5 %, at most 20 %) plus its card paydown: at most the daily limit per sending account (`[transfers] daily_limit`, default $3,000), in amounts quick to type like 999 or 1555. Savings accounts (`kind = "savings"` in `[[banking.accounts]]`, rate from the profile or `knowledge/data/savings.toml`) fund a short bank first (same bank, instant, free) and take idle cash above keep when the yearly gain passes `[transfers] min_sweep_gain` (default $25); `use = "never"` accounts are never moved. A short hub is paid before any sweep. A mistyped `use` counts as `never` and is named; `use` or `status` on a chequing account, an unknown `kind` and a card `paid_from` a savings account are errors. A `never` account that no balance matches leaves the investable amount unknown, and a savings account with no known rate never gets a move task. The reserve section ranks them and feeds the net-total options. The plan shows each account and card by its name (the profile's `name`, then the catalog name, then a readable form of the id), never its id. A typed balance is added to the ones `fetch run` verified today and wins for its own id. An account with no balance sends nothing, and a hub with none gets nothing back. A move out of an account that would end under its keep waits for pay. A card payment that relies on a waiting move waits only when the card's `pay_by` date is after `[transfers] pay_day` (the line shows "pay by 12 Jan"); with no known due date it stays a step for today. You send each one ([skill](skills/bank-balances/SKILL.md)) |
| `bin/cashcast connectors list` / `show SERVICE` | The 18 services: exports, API, actions |
| `bin/cashcast action SERVICE ACTION` | Plans a browser/API action by its risk |
| `bin/cashcast api balances SERVICE` / `api download SERVICE` | Read-only API calls with your token |
| `bin/cashcast api record SERVICE --set NAME=AMOUNT,…` · `--unset NAME,…` | Save balances read in the browser, for services with no API (Wealthsimple, Casa, Sun Life); `--unset` removes a name saved by mistake and prints only `removed` or `not found`, never a value |
| `bin/cashcast fetch run td,cibc --headed` | Sign in to several enabled banks at once. Replace the example with a comma-separated list. Omit the list to run all enabled scripts. Every headed run is one Chrome window with a tab per bank, in the kept profile `~/.local/state/cashcast/browser/<user>/shared`; it keeps your password manager. Install 1Password in that window once (the run says so when it is missing). A second run reuses the open window and its tabs, never a second one, and leaves the window open. The run notices a finished sign-in by itself and goes on; you never confirm it in chat. Sign in directly within ten minutes. Each script starts downloading as soon as its login succeeds. The batch receives no password references. Watch progress, check refusals, then retry only the missing services. A retry clears that service’s previous transfer inputs. |
| `bin/cashcast fetch run [SERVICE] [--headed] [--monthly]` / `fetch shape SERVICE` | Download exports and read balances with a script, so no AI model sees the bank pages (decision 0018). With `--headed`, each step reports its start and any stop on stderr before masked diagnostics run. Each bank is opt-in: `config set fetch.scripts all` (or a list such as `cibc,td`), and consent `actions:site-fetch`. In `cashcast.toml`, `[fetch.<service>]` holds `username` and `password` as `op://` 1Password references into a vault that a read-only service account can see (its token `CASHCAST_FETCH_OP_TOKEN` in `private/.env`; without it the script uses no 1Password and you sign in with `--headed`), and `[fetch.<service>.accounts]` maps an account's last 4 digits to a profile id (for an unlinked account, the report names a private file, `out/link-accounts-<service>.md`, with the digits and the line to add). A balance is used only when a second source agrees: the same run's download, or MoneyWiz after the sync; `transfers` and `weekly` then use it with no `--balance`. `--headed` shows the window for a passkey or code; `--monthly` adds statements. A run with no service names, the weekly and the web app's run button skip a `fetch.monthly` service that is not due and say so; naming it always runs it (`config set fetch.monthly paypal,sunlife`). `config set fetch.browser owner` runs the scripts in your own running Chrome, one new tab per bank (decision 0022; needs remote debugging switched on at `chrome://inspect/#remote-debugging`; it notices a finished sign-in itself, with no chat message). A stop names the step and every other step it skipped; `fetch shape` prints a masked outline of the page to fix the script. Needs `scripts/setup.sh` (installs `fetchers/`) and Google Chrome |
| `bin/cashcast fetch downloads` | What scripted runs saved to the inbox, left over in `downloads/`, or Chrome saved itself: counts, sizes and times per bank, no names. Read-only |
| `bin/cashcast fetch plan [--all]` / `fetch collect [--minutes N]` | Which exports are stale (newest row and newest download both older than `fetch.stale_days`, or `fetch.crypto_stale_days` for a crypto-only service; a service in `fetch.monthly`, a comma list that is empty by default, is due at 28 days and stale after 35, and the plan says its next due date) and how to get each (API, browser, or by hand); move new downloads from `~/Downloads` into the inbox unopened. Export yourself, or approve and an agent fetches them (`skills/fetch-exports`) |
| `bin/cashcast sync sheets SHEET_ID [RANGE]` | Publish the forecast table to your Google Sheet (needs consent) |
| `bin/cashcast consent list` / `grant SCOPE` / `revoke SCOPE` | What may leave the computer |
| `bin/cashcast telemetry [status\|on\|off\|send --dry-run]` | Opt-in anonymous usage counts to PostHog EU; sends nothing without consent `net:usage-counts` and a key ([exits](docs/privacy.md#exits)) |
| `bin/cashcast knowledge check` / `list` / `propose FILE` | Sourced facts: stale or unverified ones; review an update before a PR |
| `bin/cashcast knowledge refresh` | Live Bank of Canada rates (policy, prime, 1- and 5-year GIC, 10-year bond), inflation and USD/CAD, compared with the planning facts the investment plan uses; runs once a day from `cashcast` and `sync all` (setting `live.refresh`) |
| `bin/cashcast columns` | Header names and masked cell shapes of each file, to fix a parser without values |
| `engine/target/release/cashcast-engine pdf-columns FILE` | The same masked outline for one PDF statement anywhere (for example one `fetch collect` left in Downloads) |
| `bin/cashcast first-error` | Prints the first unreadable row (raw data; asks first) |

Profile settings (cards, bank accounts, income, room, goals, budget,
watchlist) live in `private/users/<you>/profile.toml`; see
`profile/profile.example.toml`. Forecast answers live in `cashcast.toml`;
see `forecast/cashcast.example.toml`.

## How the strategy works

- **Net total (the main number):** the sum of every balance cashcast knows,
  in CAD: bank accounts, wallets and other accounts classed `other` (once:
  Wise from its API), Wise in every currency (USD counted in full at the
  Bank of Canada rate), a broker savings account as cash, investments at
  market, crypto at the exchange price, minus card balances and your own
  debts. Accounts in `[moneywiz.not_tracked]` add nothing. Every other section offers options;
  each option's effect a year on the net total ranks it. Before ranking, each
  option is checked against your `[boundaries]` in `profile.toml`:

  Under the 30-day change, cashcast names what moved (at most 5 lines): first
  by part, then by source, biggest first. A source is "now counted" or "no
  longer counted" (a counting change), "value changed", or has a reading date
  that did not move. It warns when a source that held money is gone, because
  the drop may not be real. The history saves one name, part, value and
  reading date a source (no payees). Older points have no sources, and the
  page says from when they are known. **Home** shows the same lines.

  | Key | Default | Refuses an option that… |
  |---|---|---|
  | `work_hours_week`, `max_work_hours_week` | unset, 45 | adds work beyond your limit (no burnout); extra work is refused while your hours are unset |
  | `min_cash`, `margin` | your reserve floor, 5 % (0 to 20) | takes cash below the floor plus the margin; investing cash is sized to stay above it |
  | `max_risk` | your `goals.risk` | is riskier than your limit |
  | `max_new_debt` | 0 | adds debt above the limit |
  | `keep_home` | true | sells the home you live in |
  | `refuse` | none | carries a tag you refuse, such as `"leverage"` |

  Edit them in `private/users/<you>/profile.toml` (the example shows each
  key), then run `bin/cashcast net-total`. Add things the exports do not see
  under `[[net_total.items]]` (a debt is subtracted) and your own ideas under
  `[[net_total.ideas]]`; they are checked the same way. Expected returns come
  from FP Canada's projection assumptions (`knowledge/data/investing.toml`).
  `bin/cashcast config set start.net_total false` hides the start line.
- **Cash back:** fills each card's best categories up to its caps, counting
  FX fees and the rent service's fee. Rent is routed as "card A × 7 charges,
  then card B × 4" so you count charges instead of doing math.
- **Credit:** each card reports about 3% of its limit at statement close.
  Pay-down dates fall two days before each close.
- **Reserve:** emergency fund (3 months by default) plus one month of float;
  cash above that is invested FHSA → RRSP (high marginal rate) → TFSA → other.
  Cash counts Wise balances (`bin/cashcast api balances wise`) in CAD at the
  dated Bank of Canada rate, with one line per currency.
- **Interest on cash:** each balance at its own sourced rate (Wise Interest
  per currency, each bank's `interest_rate`), the interest a year, where idle
  cash earns most, and whether the transfer hub is the best place. The bank
  fee math values cash at the best rate you hold, minus what the account pays.
- **Foreign cash:** keep US dollars for US-dollar spending or US-listed ETFs
  in an RRSP, Wise's fee vs. Norbert's gambit, the T1135 check and tax on
  interest (`knowledge/data/foreign_cash.toml`).
- **Crypto:** Kraken balances (`bin/cashcast api balances kraken`) at the
  exchange's saved price in CAD, the gain at your average cost, and a warning
  when prices are over a week old. Crypto never counts as reserve cash; the
  cash you keep at Kraken does. A Casa vault, recorded in the browser, uses
  the Kraken price.
- **Investments at market:** account values recorded from Wealthsimple, Sun
  Life and E*TRADE, by tax bucket (TFSA, RRSP, FHSA, non-registered). The
  `balances` skill tries the API first, then the browser.
- **Tax:** federal and provincial brackets for 2026 with sources, RRSP refunds,
  tax on gains.
- **Learning:** each run predicts next month's spending. The review compares
  that prediction with what you actually spent, and flags a pivot after two
  misses over 15%. Facts carry review dates; `knowledge check` lists the stale ones.

The strategy is arithmetic on your data and on sourced facts. It is not
licensed financial advice.

## How the forecast works

- **Salary:** paydays per month × net pay per cheque. There is one net
  amount for January to June and one for July to December, because payroll
  deductions often max out mid-year.
- **Spending:** per category, by the trailing 12-month average, the trailing
  12-month median, the same month last year, or a flat baseline. Set it in
  `cashcast.toml` as `[forecast] method = "trailing-12 median"`. The median
  ignores one-off spike months; the average spreads them over every month.
  Before you switch, read "Net cash flow WAPE by method" in `bin/cashcast backtest`:
  it scores all four methods over the same months. Each row shows the error for
  monthly net cash flow and cumulative net cash flow. Lower is better.
  "Method check" suggests a switch only when monthly error falls at the
  displayed precision and cumulative error does not rise at full precision.
  Ties and unavailable scores cannot justify a switch. The command leaves
  your settings unchanged. Or set `method = "auto"`: the forecast then saves
  every method's prediction each run, scores them when the months pass, and
  switches by itself only behind a gate (8 past forecasts, at least 1 point
  better, still better without its best forecast, 60 days apart). It goes back
  if the new method loses. A named method always wins. `bin/cashcast backtest --learn` (always printed in auto mode)
  shows the champion, why it stayed, the honest "loop vs never switch"
  line and the 80 % range hit rate ([decision 0023](docs/decisions/0023-forecast-learns-with-a-gate.md),
  public eval in [docs/evals](docs/evals/net-worth-forecast.md)). "Net cash flow WAPE if one line were
  exact" shows where accuracy is lost: the line or category whose number falls
  most is the one to fix. The `forecast` text ends with a short "How the forecast learns" section.
- **Money that passes through:** in an `other` account (a wallet such as Wise),
  income followed within 3 days by spending of the same amount (or up to 1 %
  more, for a fee) counts as neither. Otherwise the spending would enter the
  forecast's history while that income never does. `import` lists the count
  under "rows passed through an other account".
- **Baseline:** `[forecast] baseline` is your total monthly spending, rent
  included. Only `method = "flat baseline"` scales the categories to it. With
  any other method it is a floor: when the categories add up to less, the
  forecast adds the gap as untracked spending; when they add up to more, the
  baseline changes nothing.
- **Start month:** the forecast starts this month, unless `[forecast]
  start_month` pins another month. Remove `start_month` to follow the calendar.
- **A month already under way:** your opening cash is as of today, so on the
  23rd it already holds most of the month's pay and spending. The first month
  then counts only what is still ahead of today: the paydays after today
  (every schedule; semimonthly pays on the 15th and the last day, monthly on
  the `[pay] anchor` day), rent only if its day is still ahead (`[rent] day`;
  with no day, rent counts unless the history shows it paid this month), and
  the other spending and untracked spending times days left over days in the
  month. Extra income and taxes count only when their `day` is still ahead; with
  no day set they count as already received (extra income takes `day = N`,
  taxes have no day). "Defaults used" says what the first month counts. When
  your cash balances are older than today, the month counts from the day of
  the oldest one (pay or spending between that day and today is not in the
  cash yet), and "Defaults used" says that day. On the
  1st the whole month counts, and a backtest always starts on the 1st, so its
  numbers do not change. A saved forecast still keeps the whole first month, so
  it scores against the whole imported month. "First month, mid-month" at the
  end of `bin/cashcast backtest` pretends today is the 8th, 15th and 23rd of
  each past month and prints how far month-end cash was off, counting the whole
  month and counting only what is ahead, as counts and percentages only.
- **To invest:** each month, cash above the floor that no later month needs.
  The forecast first runs with no investing. A month then invests only up to
  the lowest later month-end above the floor, so "to invest" never pushes a
  later month under it. Here "floor" means the one investing gate: the floor (or a
  higher `[boundaries] min_cash`) plus the `[boundaries] margin` (default 5 %). Every
  view uses it (decision 0020). The backtest scores net cash flow, so its miss stays the same.
- **Workbook:** every assumption is an editable cell; formulas stay live.
- **Checks:** `forecast` recomputes everything without the spreadsheet and
  evaluates the workbook's formulas, then compares the two to the cent. `numbers` does the same in Apple Numbers.
- **Forecast vs actual:** each `forecast` run saves its monthly lines in
  `data/forecasts/<date>.json`. `backtest` compares the last saved forecast
  with the months imported since, per line: net salary, extra income, rent,
  spending, taxes, net cash flow and month end. It also forecasts from each
  past month with only the history before it, and shows the misses by
  calendar month (minus means the forecast was too low). It also scores net
  cash flow on 3-month sums, where money that lands a few days early or late
  (rent on the 25th, a sale settling across month end) no longer counts as a
  miss. Categories in `skip` stay out of both the forecast and the actuals.
- **Ranges and accuracy (web app):** the Forecast view draws month-end cash, with a bar for each month's money to invest,
  as a fan chart (Recharts). The shaded band is an 80 % range: the 10th to
  90th percentile of past month-end misses at the same number of months
  ahead in the backtest. Past the longest backtested distance it widens by
  the square root of the distance. The view also shows accuracy as 100 %
  minus the backtest miss, for 3-month cash flow, month-end cash and
  single-month cash flow.
- **History window:** `import` reads up to 36 months, ending last month. A month
  counts only when most busy accounts (3 or more rows in the last two months) have
  rows to within 7 days of its end, so an export that stops on the 1st leaves that
  month out instead of scoring it as empty (the import report's first line shows
  the months). The forecast still starts this month; its 12-month lookback ends at
  the last imported month. `[window] first_month` and `last_month` pin the window.
  The backtest's "Mean miss by calendar month"
  also shows Net salary, so a missing payday stands out.
- **Rent paid ahead:** a card service such as Chexy charges rent about a week
  before it is due. Set `[rent] paid_ahead_from_day = 20` (a day from 2 to 28)
  next to `category` (for example `"Housing > Rent"`) in `cashcast.toml`: a row
  in that category, or under it, dated on the 20th or later then counts in the
  next month, the month it pays for. The forecast's own rent line also needs
  `charged`, and `category` listed in `[categories] separate`. Without it, a month where the payment way changed shows
  two rents or none, and the backtest counts that twice in net cash flow.
  Re-run `bin/cashcast import` after you set it.
- **Dated extra income:** an `[extra_income]` line can take `from`, `until`
  and `known` (each `"YYYY-MM"`). It pays only between `from` and `until`,
  and only in forecasts that start on or after `known` (a grant or lease
  date), so the backtest never uses a vest schedule before it existed.
- **Learning rule:** a model change ships only when it lowers this backtest
  miss, measured before and after (decision 0012). Two ideas failed this
  test and are not in the model: a spending method per category, and
  repeating last year's tax months. Planned one-off flows (taxes owing,
  large transfers, crypto sales) belong in `[taxes]` and `[extra_income]`.

## Layout

- `bin/cashcast`: the entry point.
- `engine/`: Rust. Exports in, aggregates out (`summary.json`, `holdings.json`).
- `engine/src/forecast/`: Rust. The forecast model, the workbook builder and checks. `forecast/` holds the Numbers export script and the example settings.
- `engine/src/core/`, `strategy/`, `tasks/`, `web.rs`: Rust. Users, consent, strategy, reminders, connectors, APIs, the web app's local API.
- `web/`: TypeScript (React, Vite). The web app's views.
- `connectors/`: one spec and one browser playbook per service.
- `knowledge/`: sourced, dated facts (tax, cards, banks, insurance, investing…).
- `.claude/`: the `/cashcast-start` command and the guided skill.
- `private/`: your data. Never tracked.

## Development

```bash
scripts/check.sh fast     # format, lint, unit, forecast, knowledge, web, engine
cd web && pnpm dev        # UI work: proxies /api to bin/cashcast web --port 8765
scripts/check.sh          # plus end-to-end tests
```

Tests use synthetic data only. Leak tests put canary strings in every
description and fail if one reaches any output. CI runs the gate on every
pull request. Draft PRs run the Linux jobs only. Mark a PR ready for review
to run the fresh Mac install check. Pushes to main and manual runs also test
both platforms. Use one manual repro run per branch. A newer CI run on the
same branch cancels the older run, including on main.

### Weekly investment strategy

Investment reviews require account-level evidence and prices at most five
calendar days old. The [investment guide](skills/money-strategy/references/investment-plan.md)
explains how the guided session refreshes positions, balances, orders and FX.
Missing or expired account checks exclude that account from current values.
Unverified prices suppress valuation and gains. Trade sizes stay on hold.

Ask your agent to **run a weekly session** or **run a monthly session**.
It checks independent sources in parallel and investigates missing transactions
and categories. It asks you about decisions the evidence cannot settle.
Review each private row in **Fix categories**. After you answer, the agent
checks the result and continues. Month-end adds the **Monthly review**
checklist and checks statements, history, balances and investment units.

The [guided review](skills/money-strategy/references/weekly-reports.md) uses
the **Weekly report** and **Monthly review** timelines. During a read,
the active row shows the current step and elapsed time. It opens when ready.
**Needs input** opens a question or review. Passed checks are collapsed.
The payment section stays hidden while checks are incomplete.
**Forecast** includes **Plan ahead** and **Investment strategy**.
You get dated steps for today and the rest of the week once verified. Each verified transfer
lists the source, destination, amount and deadline. If evidence is missing,
you get a specific check and a safe next step. Only you move money.

When newer statements contradict the forecast, the guided review records
the evidence and pauses new allocations. A standalone refresh retains that
hold. It shows the dated evidence in place of the outdated cash forecast.

Each guided decision includes a recommendation, its rationale and a Plan B
that says what would change the recommendation. Cashcast handles the matching
it can do from available records and flags anything it cannot verify.

When Cashcast has a calendar and can estimate the deduction, the report
opens with the cost of waiting, making a smaller deposit when available,
or funding the full proposal. Find the supporting figures in Investment strategy.

Ask Cashcast to revise a plan by describing the decision that is missing.
For example, “I sold a fund inside my TFSA. What should I do at settlement,
and when can I invest my next paycheque?” The guided review checks both
decisions separately. You can challenge a recommendation without a move ID.

The optional private `calendar` puts dated decisions ahead of the forecast.
Each refresh highlights this month and groups later steps by year. Past steps
stay visible by title until you confirm completion or set a new date. Review
the text when circumstances change. The calendar never places orders.

Set `enabled = true` in the private profile's `[investment_strategy]` table
([example](profile/profile.example.toml)). Map broker accounts to labels in
`[moneywiz.investments]` in cashcast.toml. A MoneyWiz installation is optional.
List labels outside the personal portfolio under `exclude_accounts`. Unmapped
positions stay separate. Exclusions apply before the review calculates realized
gains and income. Check unmapped activity and ownership when accounts share a
ticker. The full holdings report still reconciles every imported account.

- `bin/cashcast weekly` refreshes the strategy even if the forecast blocks
  new investing. Use `weekly --dry-run` for a separate
  preview. A preview never advances investment history. The report explains the
  decision first, separates examples from available cash and shows each account’s
  next step before the detailed holdings. Set `roadmap_start` in the investment
  strategy profile to anchor the one-, three- and five-year goals. Cashcast
  projects the reserve date from monthly net flows before investing. It checks
  for later dips, shows outside cash separately and tests losing extra income.
  Set `uncertain_income` to the names of extra income entries to exclude from the
  cautious path. It retains scheduled costs. The comparison does not change the forecast method or the workbook.
- The optional `restructure` list groups holdings by account. Targets split
  the group's current value. The change column subtracts existing holdings.
  Verify costs, ownership, cash and pending orders before using these estimates.
  Unknown or overlapping assignments require review. Compare the tax estimates with and
  without future payroll deductions before deciding how much to contribute.
- `bin/cashcast invest-plan` refreshes the same document and prints the review
  without running bank downloads, transfers or the rest of the weekly session.
- Guided sessions show weekly result 5 in **Investment strategy**. Outside a
  guided session, the CLI also links the local **out/investment-strategy.html**
  and **out/investment-strategy.md** exports. Existing archives stay untouched.
  For comparisons Cashcast keeps one private
  aggregate snapshot per date in `data/investment-history/`. A rerun replaces that
  date and compares to the preceding date. Account changes include cash flows.
  Investment values exclude uninvested cash. Check prices and missing cost flags.
- Set `year` and `rrsp_target` for the total planned Wealthsimple top-up. The
  review subtracts recorded Wealthsimple RRSP deposits, protects projected payroll
  and caps the scenario at remaining room. Reconcile direct transfers, receipt
  periods and unused contributions against CRA before acting. Revisit the explicit
  remaining `payroll_reserve` after each pay if configured. The target expires
  with its year. Tax comparisons require matching tax tables.
- Put taxable holdings in priority order under `sources`. Check the account's
  sale rules, cost base and replacement purchases before realizing a loss.
  No order, deposit, transfer or change to third-party settings is placed.

#### Reinvestment timing

Each enabled review applies three checks in sequence. It limits free cash to the
lower of today's balance and the forecast low after reserves, checks the entire
priced portfolio, then compares a sale with new pay or waiting. A guided weekly
session adds three reviewer critiques and revises the proposal after each.
The CLI runs local rules only. No background schedule or orders are created.

Use the dated fields under `[investment_strategy]` in the example profile.
Only subtract savings and commitments that remain in both cash numbers. Use
`free_cash` as an independent upper bound after all earmarks. A missing or stale
verification means zero new discretionary cash. Keep one original start date
and total for an active staged pool. Include every unpaid instalment in
`committed_in_cash`. Update settled purchases from receipts. Review dates never
trigger a purchase. The two-month illustration uses simple interest and linear
price changes for sensitivity, without forecasting market direction.
