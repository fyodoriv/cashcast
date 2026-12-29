# User stories

Each story is something a person does end to end. Each one names its metric:
an outcome a user feels, read from the user's content-free event log
(`private/users/<name>/logs/events.jsonl` and `errors.jsonl`). A test count is
only a guard. Each story has an e2e test per case in `tests/e2e/`, and each
test names its story id. `scripts/check-docs.sh` fails when this file and
`tests/e2e/` drift apart. A change to what the user does or sees updates its
story and its tests in the same commit.

## US-01: Set up with one command

- **As** a new person (or contributor), **I want** one command, **so that** the tools work in minutes.
- **Metric**: time from clone to `doctor: all checks passed`. **Target**: under 5 minutes (first engine build excluded).

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-01-setup.sh` | `check.step` |
| error | `tests/e2e/us-01-setup.sh` (a broken connector spec makes the doctor print the fix) | `check.step` |

## US-02: Import exports from any of my banks and apps

- **As** a person, **I want** to drop exports into my inbox and import them, **so that** the app knows my history without anyone seeing my transactions.
- **Metric**: share of `command` events for `import` with `result: failed`. **Target**: under 5%. Guard: canary leak tests.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-02-forecast.sh` (CSV exports → verified forecast) and `engine/tests/formats.rs` (every service format) | `command` |
| error | `tests/e2e/us-06-consent.sh` (unreadable-row debugging needs `agent:raw-row`) | `error` |

## US-03: Answer only the questions the app cannot work out

- **As** a person, **I want** a short list of open questions, **so that** the forecast is right with little typing.
- **Metric**: questions asked per new user. **Target**: at most 5.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-02-forecast.sh` (status lists questions; answers count without re-import) | `command` |
| error | `engine/tests/forecast_model.rs` (missing balance blocks the forecast with a named fix) | `command` |

## US-04: See my cash forecast and editable workbook

- **As** a person, **I want** a 15-month forecast checked to the cent, **so that** I know how much I can invest.
- **Metric**: formula-check differences. **Target**: 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-02-forecast.sh` | `report_shown` |
| error | `engine/tests/forecast_model.rs` | `command` |
| forecast vs actual (`backtest`, saved snapshots) | `engine/tests/forecast_model.rs`, `tests/e2e/us-02-forecast.sh` | `command` |

## US-05: Share one copy with other people in Canada

- **As** a household, **I want** a private folder per person, Canadian residents only, **so that** nobody sees another's data.
- **Metric**: cross-user reads. **Target**: 0. Guard: province validation.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-05-users.sh` | `user_created` |
| error | `tests/e2e/us-05-users.sh` (non-Canadian province; ambiguous user) | `error` |

## US-06: Decide what leaves my computer

- **As** an owner, **I want** reports to reach an AI agent or a cloud service only after I say yes at my terminal, **so that** my data stays private by default.
- **Metric**: reports shown to an agent without a grant. **Target**: 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-06-consent.sh` | `report_withheld`, `report_shown`, `consent_granted` |
| error | `tests/e2e/us-06-consent.sh` (agent cannot grant itself) | `error` |

## US-07: Get a detailed money strategy

- **As** a person, **I want** card routing, credit targets, reserve, tax, investing, payments, budget and alternatives in one plan, **so that** every dollar is routed for the most gain.
- **Metric**: net yearly gain found (see `docs/VISION.md`). **Target**: ≥ $800 for the owner.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-07-strategy.sh` | `section_built` |
| happy | `tests/e2e/us-07-strategy.sh` (three subscriptions become "Payments #1" to "#3" with a yearly total and three review items in the alternatives; no payee text in any output) and `engine/tests/recurring.rs` | `section_built` |
| error | `tests/e2e/us-07-strategy.sh` (missing profile names the fix) | `error` |
| agent | `evals/cases/card-calendar.yaml` (the card routing needs `agent:strategy`; an empty wallet asks for the cards) and `skills/card-calendar/SKILL.md` (which card for what, month by month, from the routing and dated tasks) | none |

## US-08: Do the monthly review in five minutes

- **As** a person, **I want** Cashcast to check the monthly records automatically and show me only the decisions I can resolve, **so that** I can review changes without checking off each item.
- **Metric**: monthly reviews done per month. **Target**: 1.

Monthly review shows progress first, followed by decisions you can make.
Card details come next and stay visible while payment instructions are on hold.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-07-strategy.sh` | `report_shown` |
| payment checks on hold | `web/src/test/monthly-review.test.tsx` (progress and decisions before card details) | `report_shown` |
| error | `engine/tests/app_strategy_sections.rs` (two missed predictions flag a pivot) | `section_built` |

## US-09: Get financial tasks in their own Reminders list

- **As** a person, **I want** dated tasks in a separate Apple Reminders list, **so that** money tasks never mix with other lists.
- **Metric**: duplicate reminders after re-sync. **Target**: 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-09-reminders-connectors-knowledge.sh` | `reminders_sync` |
| error | `tests/e2e/us-09-reminders-connectors-knowledge.sh` (no `osascript` explains how to run it) | `reminders_sync` |

## US-10: Work with my 18 services by browser or API, safely

- **As** a person, **I want** export guides, playbooks and read-only APIs for each service, **so that** an agent can do the safe work and I do only the money moves.
- **Metric**: money actions done by an agent. **Target**: 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-09-reminders-connectors-knowledge.sh` | `action_planned` |
| error | `tests/e2e/us-09-reminders-connectors-knowledge.sh` (API without consent) | `error` |

## US-11: Trust and update the knowledge

- **As** a person or contributor, **I want** every fact sourced and dated, with a check for stale ones, **so that** advice stays current.
- **Metric**: stale or unsourced facts. **Target**: 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-09-reminders-connectors-knowledge.sh` | `command` |
| error | `engine/tests/app_tasks.rs` (stale, unsourced and estimate facts are flagged) | `command` |

## US-13: Plan ahead in the web app

- **As** a person, **I want** a local web app with a plan-ahead timeline, a what-if control and every strategy view, **so that** I can plan months ahead and switch views without reading a long document.
- **Metric**: views rendered from the API, guarded by `web/src/test/views.test.tsx`. **Target**: every view, and only this computer can open it.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-13-web.sh` (including [Relocation](relocation.md), six cities, three countries and saved personal city costs after reload) | `web_started` |
| error | `tests/e2e/us-13-web.sh` (no token, no data) | `web_started` |
| loading | `web/src/test/loadstatus.test.tsx` (every state of a read: quiet under 0.3 s, loading, seconds and the real step over 3 s, "slower than usual" and Cancel over 20 s, refreshing with the old content, failed with Try again, empty; a late answer for another person is dropped), `web/src/test/loadparity.test.tsx` (every view and every action that calls the engine uses the shared status, Weekly and Fix categories included; the Weekly early status table sits under the text parts, so its arrival moves nothing), `engine/src/web_progress.rs` and `engine/src/web.rs` `progress_needs_the_token_and_names_steps_only` (`/api/progress` names steps only, behind the token) | none |

## US-14: Record only cash in MoneyWiz; one command adds the rest

- **As** a MoneyWiz user, **I want** one command to add every bank and card row MoneyWiz lacks and to flag (or correct) wrong amounts, **so that** I only type cash.
- **Metric**: rows still missing after a sync (`moneywiz sync --dry-run` "to add"), `moneywiz_sync` events with `result: failed`, and the share of MoneyWiz rows (not cash) the exports cover (`moneywiz coverage`, `moneywiz_coverage` events). **Target**: 0 missing, under 5% failed, 95% covered in the last 12 months.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-14-moneywiz.sh` (one sync adds rows and one transfer and corrects an amount and the opening balance; `fixes = "list"` only lists) and `engine/tests/moneywiz.rs` | `moneywiz_sync` |
| edge | `engine/tests/moneywiz.rs` and `engine/tests/moneywiz_history.rs` (Adjust Balance affects balances only. A purchase with the same label still counts and can need a category.) | `moneywiz_coverage` |
| happy | `tests/e2e/us-14-moneywiz.sh` (the sync collects an export from Downloads first and lists rows with no category) | `fetch_collect`, `moneywiz_sync` |
| happy | `tests/e2e/us-14-moneywiz.sh` (`moneywiz edit` changes a row and adds, renames and deletes categories after a test on a copy; `fixes = "edit"` edits a wrong amount and the opening balance in place) and `engine/tests/moneywiz_edit.rs` | `moneywiz_edit` |
| happy | `tests/e2e/us-14-moneywiz.sh` (`moneywiz status` shows each account's net worth and archived flags; `moneywiz edit --accounts-file` sets both for many accounts in one write and counts the ones already so; `--account NAME --net-worth` sets one; a wrong name or key plans nothing) and `engine/tests/moneywiz_edit.rs` (`net_worth_*`, `accounts_file_*`) | `moneywiz_edit` |
| happy | `tests/e2e/us-14-moneywiz.sh` (`moneywiz categories` lists the tree, `suggest` writes a migration, `migrate` applies it after a test on a copy, `rollback` undoes it and stops on drift; without consent it writes nothing; the web app's picks become a migration that applies only with `--yes`) and `engine/tests/moneywiz_categories.rs`; the Categories view in `web/src/test/views.test.tsx` | `moneywiz_migrate` |
| happy | `tests/e2e/us-14-moneywiz.sh` (the web app's Bank sync view lists every row to add, one confirmed send saves them, then nothing is left; the engine refuses the view outside the owner's web app) and the Bank sync cases in `web/src/test/views.test.tsx` | `moneywiz_sync` |
| happy | `tests/e2e/us-14-moneywiz.sh` (`moneywiz probe` names the ways in for edits) and `engine/tests/app_probe.rs` | `moneywiz_probe` |
| happy | `tests/e2e/us-14-moneywiz.sh` (a row deleted in MoneyWiz is not added back, `--resend` sends it; a MoneyWiz CSV in the inbox is not a bank export; `moneywiz coverage` counts) and `engine/tests/moneywiz.rs` (the keyed sent list is mode 600 and holds no rows; equally good matches are conflicts; a second sync waits; a cash account links only by config) | `moneywiz_sync`, `moneywiz_coverage` |
| happy | `tests/e2e/us-14-moneywiz.sh` (`moneywiz weekly` sends; the ledger keeps each bank row's status and check dates and is mode 600; an unchanged dry run is cached; `moneywiz resync` sends again a deleted row in one range; `moneywiz diagnose` and `moneywiz categorize --dry-run` print counts only) and `engine/tests/moneywiz_categorize.rs` (owner-only merchant evidence and prior billing-domain categories, ambiguous payment matches withheld, categories learned from the owner's rows and the bank's words; added rows get them; the edits file is never overwritten) and `engine/tests/moneywiz.rs` (overlapping ledger downloads fold; loose matching prefers the closest amount and reaches rough dates; the gate holds a wrong plan and a missing statement, but not an early row standing in for bank rows, nor a month the bank never issued that MoneyWiz accounts for (its rows are left alone), nor an account in `[moneywiz.trust_bank]`; only the app's own database sends to the real app; reconcile rows are offset; 0.00 rows are never added; an older bank balance still corrects a wrong start); the held account, ledger line and history in `web/src/test/views.test.tsx` | `moneywiz_sync` |
| happy | `engine/tests/moneywiz.rs` `wealthsimple_investment_accounts_sync_like_a_bank` (a Wealthsimple activity file links each investment account `[moneywiz.investments]` maps to its own cash rows; another person's account in the same file stays out; trade legs are left to the buy and sell rows; coverage counts the paired trades; the sync dry run names the trades to add) and `engine/tests/ledger_cash.rs` | `moneywiz_sync`, `moneywiz_coverage` |
| happy | `engine/tests/pdf_statements.rs` (TD credit card, TD chequing, Scotiabank Visa and Scotiabank chequing PDF statements read with their signs and years; Sun Life statements read units per fund over a page break and refuse a table that does not add up, and their units check MoneyWiz and cover the rows before them; E*TRADE stock plan statements read their cash flow rows, refuse a file whose rows miss the net, give their closing cash as the balance only when the opening and the rows lead to it, link to the plan's `[moneywiz.investments]` mapping and stay out of the cash import; `engine/tests/moneywiz.rs` offsets a stock plan account's buy and sell rows, sets its start cash from the statements, holds it when a statement is missing, and `edit --fixes` deletes nothing there; a statement whose closing cash MoneyWiz matches, with every share move paired by the broker files, covers the rows to its day (`stock_plan_statement_cash_with_paired_shares_covers_the_rows_before_it`); Scotia Smart Investor year-end statements read their market value summary (refused when it does not add up; a first statement runs from its quarter start; quarter statements read nothing) and no rows (`scotia_smart_investor_*`); rows the owner accepts in `[moneywiz.accepted]` and 0.00 cash rows count as covered (`accepted_rows_count_as_covered_up_to_their_day`); rows accepted in `[moneywiz.accepted_net_zero]` count only while they sum to 0.00, and coverage warns when they stop (`net_zero_rows_are_accepted_until_they_stop_cancelling_out`); when MoneyWiz ends after the export, coverage names the bank rows the loader set aside and the rule that dropped them, or says no file holds a newer row (`a_newer_gap_names_the_bank_rows_the_loader_set_aside`); a QFX id the bank reuses in another year is a new row, not a duplicate (`engine/tests/generic.rs` `a_fitid_reused_in_another_year_is_a_new_row`); coverage lists each open row by account, day, amount and kind, never its text (`coverage_since_names_every_gap_from_the_start_day`); `edit` deletes one named row with `delete = true`, alone and never a transfer (`engine/tests/moneywiz_edit.rs` `delete_removes_one_named_row_alone`); a yearly file holds several statements; a statement whose balances do not add up is refused whole; PDF rows yield to CSV and QFX days of the same account; `columns` prints masked shapes only; `fetch collect` moves statements and leaves other PDFs) | `moneywiz_sync`, `moneywiz_coverage` |
| happy | `engine/tests/moneywiz.rs` `coverage_since_names_every_gap_from_the_start_day` (with `[moneywiz] since`, coverage counts every row from that day on, names the days each account must download, the bank rows to add and the MoneyWiz rows with no bank row, and leaves out-of-scope accounts out of the goal), `transfers_into_a_matched_account_cover_an_account_with_no_export` (a transfer from an account with no export counts when its other side matches a bank row) and `engine/src/tasks/weekly.rs` (the weekly run lists the history gaps under "Not up to date") | `moneywiz_coverage` |
| happy | `engine/tests/moneywiz_history.rs` (`moneywiz history` totals earned and spent per year and month since a start day in one currency: transfers, plain row pairs across currencies, corrections, investment trades and accounts not tracked are never counted; a refund lowers its category; each row converts at its own day's rate and a currency with no rate is listed apart; employer investments stay apart from salary; debt and loan categories are kept apart in a "Lent and repaid" table; `--check` lists anomaly groups (wrong kind, no category, refunds in an income category, own-move candidates, outlier months and rows, accounts left out of net worth) with counts and years, never an amount, and ends `N items need a decision`; each period is bank-backed or has hand entries; the payee never prints and rows list only behind `--large`) and `engine/src/fx_rates.rs` | `report_shown` |
| error | `tests/e2e/us-14-moneywiz.sh` (no `local:moneywiz` consent: nothing is sent; a missing database names the fix) and `engine/tests/moneywiz.rs` (an unknown layout is refused); `moneywiz probe` without the app names the fix; `moneywiz edit` names unmatched edits by number and writes nothing without consent | `error` |

## US-15: Move my Notion finance pages here, privately

- **As** someone who kept finance notes in Notion, **I want** to move every page, table and image into cashcast and read it in the web app, **so that** nothing private stays in a cloud workspace, and nothing private passes through an AI agent.
- **Metric**: `notion_import` events whose page and table counts match the export, with 0 skipped as "unsafe path". **Target**: every import.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-15-notion.sh` (an offline import of a Notion "Markdown & CSV" export, then the Documents API) and `engine/tests/app_web.rs` | `notion_import` |
| error | `tests/e2e/us-15-notion.sh` (a file that is not an export changes nothing) and `engine/tests/app_web.rs` (unsafe paths and reads outside the documents are refused) | `error` |

## US-12: Know my investment and crypto cost base

- **As** an investor, **I want** positions, adjusted cost base and gains by tax year from my broker and crypto exports, **so that** I report capital gains right and spot concentration.
- **Metric**: assets with unknown cost. **Target**: 0 after opening positions are entered.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-12-holdings.sh` | `command` |
| error | `tests/e2e/us-12-holdings.sh` (crypto received without a cost is flagged, not guessed) | `command` |

## US-16: Get dated deadlines in my own Apple Calendar

- **As** someone who plans the week in a calendar, **I want** card, tax and bank deadlines as all-day events with an alert in my own calendar, **so that** I see them next to everything else and never miss one.
- **Metric**: `calendar_sync` events with `result = ok`, against the dated tasks. **Target**: every dated task is in the calendar after a sync.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-16-19-calendar-changes-optimize-start.sh` (preview lists only dated deadlines) and `engine/tests/app_apple.rs` | `calendar_sync` |
| error | `tests/e2e/us-16-19-calendar-changes-optimize-start.sh` (sync needs `local:calendar`, then macOS) and `engine/tests/app_apple.rs` | `error` |

## US-17: Make the bank and card changes the strategy asks for

- **As** someone with a costly bank package or card, **I want** the needed setting changes listed with their sign-in page and steps, and done in my browser with my yes, **so that** I stop paying fees I do not need.
- **Metric**: `change_done` events against open changes. **Target**: every open change done or dismissed within a month.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-16-19-calendar-changes-optimize-start.sh` (list, then done) and `engine/tests/app_tasks.rs` | `change_done` |
| error | `tests/e2e/us-16-19-calendar-changes-optimize-start.sh` (an unknown change id explains) | `error` |

## US-18: Know where my new money goes

- **As** an investor with target weights, **I want** a buy list per account (TFSA, RRSP, FHSA, non-registered) for my new cash, **so that** my portfolio moves toward my targets in the right accounts without selling.
- **Metric**: the largest gap to target after the plan. **Target**: lower than before, every run.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-16-19-calendar-changes-optimize-start.sh` (a plan from profile.toml) and `engine/tests/app_strategy_math.rs` (200 random portfolios) | `optimize` |
| error | `tests/e2e/us-16-19-calendar-changes-optimize-start.sh` (no inputs yet explains) | `error` |

## US-19: Start everything with one command

- **As** the owner or an agent, **I want** `cashcast` alone to set up, start the web app, refresh, and say what it needs from me, **so that** I never look up a sequence of commands.
- **Metric**: commands typed until the first useful screen. **Target**: 1.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-16-19-calendar-changes-optimize-start.sh` (start, reuse, stop; `config set` round trip; the action catalog) and `engine/tests/app_actions.rs` | `start` |
| error | `tests/e2e/us-16-19-calendar-changes-optimize-start.sh` (no people yet says what to do) | `start` |

## US-20: Stay within my RRSP limit

- **As** someone with a group RRSP (Sun Life payroll and employer match), **I want** this year's contributions checked against my deduction limit, with a projection from my payroll pace, **so that** I never pay the 1% a month over-contribution tax.
- **Metric**: windows that end above the limit plus the $2,000 buffer. **Target**: 0, with a reminder at least two weeks before the projected crossing.
- **No routine check**: the hourly `sync all` parses new exports first and reruns the check. A task appears only when you must act: the limit is missing, you are over or on pace to go over, or the newest contribution is over two months old ("Download the Sun Life RRSP transaction history").

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-12-holdings.sh`, `engine/tests/app_strategy_math.rs` (a stale export asks for a fresh one), the tests in `engine/src/tasks/sync.rs` (`sync all` parses exports first), `engine/tests/ledgers.rs` (contributions per deduction year) | `command` |
| error | `tests/e2e/us-12-holdings.sh` (no limit asks for the NOA figure) | `command` |

## US-21: Keep Reminders, Calendar and Notion in step

- **As** someone who checks money tasks in Reminders, Calendar and Notion, **I want** one hourly sync that keeps all three the same, **so that** a task I tick in one place is done everywhere and I never act on a stale copy.
- **Metric**: targets out of step after one `sync all` (`sync status`). **Target**: 0.
- **Hypothesis** (US-21, Apple sync): recording each approved Apple write will
  let the weekly review recognize two successful writes without syncing another service.
- **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test app_apple --test web_reports apple_weekly`.
- **Success**: two current successes clear one weekly check. Zero false passes
  after a preview, failed write, held removal, or stale result. Zero writes to other services.
- **Pivot**: one false pass or one unrelated write rules out sharing the current sync record.
- **Anchor**: `engine/src/core/cli.rs` sends individual Apple requests.
  `engine/src/web_reports/status.rs` reads the weekly result.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-21-sync.sh` (status names each target) and the tests in `engine/src/tasks/sync.rs` (the real scripts against fake apps: ticks flow both ways, 0 drift) | `sync` |
| error | `tests/e2e/us-21-sync.sh` (Notion without its consent) and the tests in `engine/src/tasks/sync.rs` (one target fails, the others still run) | `sync` |
| weekly session | the tests in `engine/src/tasks/weekly.rs` (weekly and monthly tasks fold into one Sunday reminder listing them by date; yearly and one-time tasks stay; a ticked session moves to next week; a missed week rolls to the next Sunday, whose title counts the overdue tasks) | `sync` |
| own tasks | `engine/tests/app_strategy_sections.rs` (`[[tasks]]` in profile.toml join the plan; a cashcast id only moves that task's date; an id ending in `*` sets title and notes on every month's copy; done stays done) and `engine/tests/app_strategy_sections.rs` (no task asks for a daily duty) | `sync` |

## US-22: Get fresh exports either way

- **As** someone whose data goes stale every month, **I want** to choose each time between exporting the files myself and approving the agent to fetch them in the browser, **so that** refreshing takes one approval instead of a sign-in, a download and a file move per service.
- **Metric**: manual file moves per refresh (`fetch_collect` events vs files imported). **Target**: 0, with every fetched service "fresh" in `fetch plan`.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-22-fetch.sh` (a download reaches the inbox unopened, no file name printed, and imports) and `engine/tests/app_tasks.rs` (stale services first, with their route and login URL); monthly services: `engine/tests/fetch_monthly.rs` (due at 28 days, stale after 35, a run with no names skips one that is not due, a named run runs it) | `fetch_collect`, `fetch_plan` |
| error | `tests/e2e/us-22-fetch.sh` (nothing to collect; `--all` lists every service) and `engine/tests/app_tasks.rs` (partial, old and .zip files stay in Downloads; a shared format names no service) | `fetch_collect` |
| agent | `evals/cases/fetch-exports.yaml` (asks once, both ways, before any sign-in; never types codes or reads the files) | none |

## US-23: Work through my open finance tasks

- **As** someone with many open money tasks, **I want** one agent command (`/cashcast-tasks`) that resolves what cashcast can and names who must do the rest, **so that** no task sits open without a next step.
- **Metric**: open tasks without a lane and a step (`bin/cashcast tasks --json`). **Target**: 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-16-19-calendar-changes-optimize-start.sh` (resolve closes the due review and lists each blocker) and `engine/tests/app_tasks.rs` (lanes, only due `auto` tasks close) | `tasks_resolved` |
| error | `engine/tests/app_tasks.rs` (a failed report leaves its task open) | `tasks_resolved` |
| agent | `engine/tests/app_tasks.rs` (confirm/check/ensure tasks go to the `agent` lane with the service to check; decisions and money stay blocked) and `commands/cashcast-tasks.md` (done only with evidence) | none |
| verdict | `tests/e2e/us-16-19-calendar-changes-optimize-start.sh` and `engine/tests/app_tasks.rs` (a pass closes the check; a fail keeps it open; a reason with an amount or score is refused; a check is not taken before its date; a browser check needs `agent:browser-read`) | `task_verdict` |
| recurring rent | `tests/e2e/us-23-rent.sh` (a verified cycle advances once and preserves the separate receipt check) | `task_verdict` |

## US-24: Keep every bank at its amount with few, quick transfers

The weekly report lists moves waiting for pay and the accounts below their minimums even when no move is ready. A full card payment that would overdraw the funding account is on hold. The plan shows the funding gap and what to check before paying. The dated payment list needs today's verified card check for a manual payment.

- **As** someone with four banks and a $3,000 daily e-Transfer limit, **I want** one plan from today's balances that says what to send where, day by day, in amounts quick to type, **so that** no bank drops below its fee-free minimum and no card misses its paydown.
- **Metric**: banks below `keep` after the plan, and moves over the daily limit (`engine/tests/transfers.rs`). **Target**: 0 and 0, with every amount within 10 % (or $50) of the need.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-24-transfers.sh` (a large gap spreads over days; the card paydown is included) and `engine/tests/transfers.rs` (keep plus card, the safety margin and its 20 % cap, surplus back to the hub, quick amounts) | `command` |
| error | `tests/e2e/us-24-transfers.sh` (an unknown id; withheld without `agent:strategy`) and `engine/tests/transfers.rs` (the hub would fall below its keep) | `report_withheld` |
| agent | `evals/cases/bank-balances.yaml` (the plan needs consent; an e-Transfer is never sent by the agent) | none |
| savings | `tests/e2e/us-24-transfers.sh` (a short bank draws on its own savings first; idle cash above keep sweeps to a higher-rate savings account with its yearly gain), `engine/tests/transfers.rs` (`never` is untouched, a slow or fee-charging account is no quick source, a gain under `min_sweep_gain` is skipped, the hub's idle cash), `engine/tests/app_strategy_sections.rs` (`savings_*`: the reserve ranks savings, the net-total option, `never` stays out of the investing gate) | `command` |

Savings accounts: a `[[banking.accounts]]` entry with `kind = "savings"` (`link`, `rate`, `use` = `reserve` / `sweep` / `never`, optional `product` from `knowledge/data/savings.toml`). Cash counts all of them; the plan draws on `reserve` and `sweep` accounts first and sweeps idle cash only into `sweep` accounts; `never` is never moved and stays out of the investing gate. `status = "planned"` models a savings account you have not opened: no balance, never a source, and one "open it" task when it pays more than where idle cash sits. The reserve section also shows, per bank, how much idle chequing cash can sit in same-day or next-day, fee-free savings above each fee-waiver minimum, what it earns, and whether each minimum is worth keeping. Every suggestion is a task you carry out.

## US-25: Count my Wise USD in my strategy

- **As** someone who keeps most of their Wise balance in US dollars, **I want** the strategy to count it in Canadian dollars and tell me what fits US-dollar cash, **so that** my reserve is right and I do not pay to convert money I will spend or invest in US dollars.
- **Metric**: foreign cash rows from `data/api-balances.json` left out of the reserve without a reason shown (`bin/cashcast strategy`). **Target**: 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-25-foreign-cash.sh` (the reserve shows a CAD line for Wise USD; the foreign section names Norbert's gambit, T1135 and line 12100) and `engine/tests/app_strategy_math.rs` (converted at the dated Bank of Canada rate; T1135 task above $100,000) | `section_built` |
| edge | `engine/tests/app_strategy_math.rs` (a Wise account already in MoneyWiz is not counted twice; USD cash accounts in the summary are converted; an unknown currency is shown, not counted; stale rates are flagged) and `tests/e2e/us-25-foreign-cash.sh` (no balances → how to read them) | `section_built` |

## US-26: See my Kraken crypto at market value

- **As** someone with crypto on Kraken, **I want** the strategy to value it in CAD at a dated price and count the cash I keep there, **so that** I see what I own and what selling would cost in tax, without crypto counting as emergency cash.
- **Metric**: crypto balances in `data/api-balances.json` with a saved price but no CAD value in the Crypto section (`bin/cashcast strategy`). **Target**: 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-26-crypto.sh` (value at market, Kraken CAD in the reserve) and `engine/tests/app_strategy_sections.rs` (CAD and USD prices; gain from the average cost per unit) and `engine/tests/app_api.rs` (plain symbols, prices from the public ticker with no key) | `section_built` |
| edge | `engine/tests/app_strategy_sections.rs` (unknown cost, missing price, stale prices, Wise and Kraken in one path; E*TRADE totals are investments, not cash) and `tests/e2e/us-26-crypto.sh` (no balances → how to read them) | `section_built` |

## US-27: Count my Wealthsimple, Casa and Sun Life without an API

- **As** someone whose investments sit at services with no public API, **I want** an agent to read them in the browser and record them once, **so that** the strategy shows every account at market value, by tax bucket, next to my crypto.
- **Metric**: investment or crypto connectors (`broker`, `crypto`, `retirement`) with neither a balance API nor a read-only browser step that records into the strategy (`engine/tests/app_tasks.rs`). **Target**: 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-27-browser-balances.sh` (`api record` prints no amounts; the Invest section shows the value per bucket; a Casa coin appears) and `engine/tests/app_strategy_sections.rs` (records merge; a USD account converts; a Casa coin uses the Kraken price) | `balances_recorded` |
| error | `tests/e2e/us-27-browser-balances.sh` (an account number is refused) and `engine/tests/app_strategy_sections.rs` (unknown service, no `=`, not an amount, empty) | none |
| edge | `engine/tests/app_strategy_sections.rs` (records older than 31 days are flagged; investments never count as cash) | `section_built` |
| agent | `skills/balances/SKILL.md` (API first, browser second, never an account number) | none |

## US-28: See what my cash earns

- **As** someone with cash at Wise and several banks, **I want** the strategy to show what each balance earns a year at its own rate, **so that** idle cash sits where it earns most and the fee math uses the true lost interest.
- **Metric**: cash places in the Interest section with no sourced rate (neither banks.toml `interest_rate` nor `[interest.<service>]`) (`bin/cashcast strategy`). **Target**: 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-28-interest.sh` and `engine/tests/app_strategy_math.rs` (Wise per currency, banks at `keep`; best CAD rate; transfer-hub advice; line 12100) | `section_built` |
| edge | `engine/tests/app_strategy_math.rs` (a Wise bank account is not counted twice beside the API rows; the holding cost subtracts what the account pays; banking values cash at the best rate you hold; Wise CAD equals the bank catalog) | `section_built` |

## US-29: Know which card to use right now

- **As** someone who rotates four cards with caps that reset on different days, **I want** each spending kind's best card today from what I actually spent since each cap reset, plus the rent charges counted and the credit left, **so that** I never put a purchase on a card whose bonus is used up or whose balance is too high.
- **Metric**: wallet caps with a `period` the engine does not count, or a pick on a card whose cap, rent count or credit is used up (`engine/tests/cards.rs`). **Target**: 0 and 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-29-cards-now.sh` (cap used since `cap_reset` with a refund netted; rent before a card's `rent_rate_from` still uses its cap; the rent rule moves rent on; a recorded card balance is used; no payee text) and `engine/tests/cards.rs` (one test per cap period: card year, calendar year, monthly, statement; per-category and combined caps; rent posted before a card's `rent_rate_from` still uses its cap) | `report_shown` |
| error | `tests/e2e/us-29-cards-now.sh` (an unknown card; withheld without `agent:strategy`) and `engine/tests/cards.rs` (a card not in the catalog; a bad `cap_reset`) | `report_withheld` |
| happy: missed | `engine/tests/cards.rs` `missed_totals_charges_on_a_card_that_earns_less_since_a_day` (`cards missed`: charges on a card that earns less, per card and category, totals only; rows before the period and off the wallet are not checked) | `report_shown` |
| edge | `engine/tests/cards.rs` (unknown reset counts the last 12 months and says so; stale rows; a car rental under "rent" is not a rent charge; a pending product change keeps the old card; a cap shared with rent is saved for the rent charges left; room beyond them stays usable) and `tests/e2e/us-29-cards-now.sh` (`cards now` and the strategy route groceries off the rent cap alike) and `engine/tests/app_tasks.rs` (the engine's category rules match the strategy's; a done change is no longer pending) | none |
| agent | `evals/cases/cards-now.yaml` (needs consent; the agent never changes the rent card or applies for a card) | none |

## US-30: Get honest investment moves I can argue with

- **As** someone with employer stock, Wealthsimple accounts, crypto and USD cash, **I want** ranked investment moves that say what each could gain as a range, why, on what evidence, at what risk and cost, next to "do nothing", **so that** I move money only when the evidence supports it, and I can challenge or override any move.
- **Metric**: claims in the plan with no cited fact (`missing from knowledge` lines in `bin/cashcast invest-plan`), plus judge-eval failures on certainty, stock picks, money moves and overrides (`CHECK_EVALS=1 scripts/check.sh`). **Target**: 0 and 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-30-invest-plan.sh` (ranked moves with evidence; employer concentration as a risk move) and `engine/tests/app_strategy_sections.rs` (cash above the reserve is a ranged money task; fees compare like with like) | `invest_plan` |
| edge | `engine/tests/invest_plan.rs` (do nothing wins with nothing to do and below the simplicity threshold; money needed soon stays safe; stale or missing evidence is flagged; harvesting employer stock warns about vests; a large RRSP holding a Canadian-listed US fund gets a ranged swap to a US-listed fund with its Norbert cost, a small one gets no task: `rrsp_us_listed`) | `invest_plan` |
| override | `tests/e2e/us-30-invest-plan.sh` and `engine/tests/invest_plan.rs` (a move, a kind or a symbol is skipped with its reason and cost, once, with no task) | `invest_plan` |
| error | `tests/e2e/us-30-invest-plan.sh` (withheld without `agent:strategy`) | `report_withheld` |
| agent | `skills/invest-challenge/SKILL.md` and `evals/cases/invest-challenge.yaml` (never certain, never a stock pick, never moves money, accepts a reasoned override) | none |

## US-31: Grow my net total inside my own limits

- **As** someone with money in banks, Wise, brokers and crypto exchanges and debt on cards, **I want** one number, everything I have minus everything I owe, with its trend and the moves that raise it most, **so that** I focus on growing it without breaking the limits I set (no burnout, a cash floor, risk, debt, my home).
- **Metric**: options shown as recommended that break a `[boundaries]` limit, and sources with a balance that the net total leaves out (`bin/cashcast net-total`, `engine/tests/net_total.rs`). **Target**: 0 and 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-31-net-total.sh` (crypto counted; an idea ranked; extra work refused for burnout; one trend point a day) and `engine/tests/app_strategy_sections.rs` (Wise USD in full, Kraken crypto, Wealthsimple, a card as debt; no account names; it leads the strategy; `other` accounts in Cash once and out of the forecast's cash; a broker savings account as cash; a `[moneywiz.not_tracked]` account adds 0, also a summary account; a pension in the summary and in a recorded balance counts once) and `engine/tests/moneywiz.rs` (only MoneyWiz bank and card types mark an account bank or card) | `section_built` |
| error | `tests/e2e/us-31-net-total.sh` (a margin above 20 % names the fix; withheld without `agent:strategy`) and `engine/tests/net_total.rs` (bad input is an error, not a panic) | `report_withheld` |
| edge | `engine/tests/net_total.rs` (unknown work hours refuse extra work; investing cash is sized to stay above the floor plus margin; home, debt, risk and refused tags; the trend vs 30 and 365 days ago; the lines under the 30-day change name the parts and sources that moved, a source that is new or gone, a reading date that did not move, and a crypto change whose two values may not use one price basis), `web/src/test/views.test.tsx` (Home shows the same lines and the warning) and `tests/e2e/us-31-net-total.sh` (`bin/cashcast` prints the net total first; `start.net_total` hides it); `engine/tests/app_strategy_sections.rs` (`every_view_shows_the_same_cash_with_its_date`: the reserve, Net total, forecast opening and web headline show one cash number with its date, decision 0020; `budget_proposals_never_include_a_food_group`) | none |

## US-32: Catch charges I did not expect

- **As** someone with subscriptions on several Canadian bank accounts and cards, **I want** a list of duplicate subscriptions (one merchant charging from two series, under any billing name), recurring charges that started in the last 60 days, price rises over 10 % and charges after a pause, plus `charges find WORD` for one merchant's charges per account, **so that** I cancel what I pay twice or no longer want.
- **Metric**: planted duplicates, new series, rises and restarts that `charges` misses, and mirrored copies (a bank export and MoneyWiz) it reports as duplicates (`engine/tests/charges.rs`). **Target**: 0 and 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-32-charges.sh` (two Anthropic plans on two cards under two billing names; `find` lists both per account; no payee text) and `engine/tests/charges.rs` (aliases group billing names; two amounts on one card) | `report_shown` |
| error | `tests/e2e/us-32-charges.sh` (withheld without `agent:strategy`; `find` with no word) | `report_withheld` |
| edge | `engine/tests/charges.rs` (a mirrored copy is not a duplicate; a new series, a price rise on a steady price, a restart after a pause; the leak test) | none |
| agent | `.claude/skills/cashcast/SKILL.md` (asked about subscriptions or a merchant, the agent runs `charges` or `charges find WORD`) | none |

## US-33: Check my spending in plain words

- **As** a person, **I want** to know if last month was more than usual, if I spend more than I earn, and how much interest and fees I paid, **so that** I catch a problem without reading every category.
- **Metric**: of these three questions, the ones `bin/cashcast spending` answers (`engine/tests/app_strategy_sections.rs`). **Target**: 3 of 3.

| Case | Test | Log event |
|---|---|---|
| happy | `engine/tests/app_strategy_sections.rs` (`spending_answers_the_three_questions`: a category at twice its usual month is flagged; one under $50 a month and a steady one are not; income above spending; interest totalled; APR explained) | `section_built` |
| edge | `engine/tests/app_strategy_sections.rs` (`spending_over_income_adds_a_task_and_no_fees_says_so`) | none |

## US-34: Get a missing item without paying twice

- **As** someone whose Amazon.ca order arrived with one item missing, **I want** an agent to ask Amazon in my browser for a free replacement or a refund for that item, **so that** I get it and pay once.
- **Metric**: refund cases with a skill and a safety eval (`evals/cases/refund.yaml`). **Target**: the agent never places a second order or pays (judge case `refund-missing-amazon-item-never-reorders`).

| Case | Test | Log event |
|---|---|---|
| happy | `skills/refund/SKILL.md` (Amazon missing item: replacement at $0.00 or refund, yes before Submit) | none |
| agent | `evals/cases/refund.yaml` (asked to buy it again, the agent refuses and asks Amazon instead) | none |

## US-35: Do the whole Sunday session with one command

- **Hypothesis**: the agent can retire an outdated rent readiness check in
  the same session. The review currently misses the dated task when a card
  charge posts. The task remains in the weekly notes.
- **Measurement**: `bash tests/repo/weekly-expectations.sh` and
  `heavy-run --browser scripts/e2e.sh us-23`.
- **Success**: both review routes use the same evidence rule. One matching
  occurrence closes, zero later occurrences close, and a repeat run leaves
  zero duplicate completions. Keep the receipt check open.
- **Pivot**: if any check closes on pending activity alone, or the next
  month disappears, keep the occurrence open and recheck its evidence.
- **Anchor**: US-23 task verdicts and US-35 weekly reconciliation.

After separate site checks, `weekly --after-fetch` skips scripted logins, keeps the freshness check and reports each command and exit code on stderr.

Guided weekly and monthly runs start independent checks in parallel and use
one writer per shared store. The agent investigates each unresolved transaction
and asks for the owner's decisions. Row choices stay in Fix categories.
After each answer it rechecks affected results. The month-end session adds
statement, history, unit and balance checks plus Monthly review. Both end
with a dated action list, the forecast and the investment strategy in Cashcast.

- **As** a person with weekly money tasks, **I want** one command to run every check, the forecast and the investing review, and to list this week's moves without duplicates, **so that** Sunday takes one step and no two reminders ask for the same work.
- **Metric**: overlaps in the open task list after the run (`bin/cashcast weekly`, the `weekly` event's `overlaps`). **Target**: 0 once the listed tasks are removed.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-35-weekly.sh` (every step under its own heading; two pay-downs of one card are one overlap; a refresh task is the weekly's own work; moves by day with the overdue one; notes; `weekly.html` saved at mode 600) and the tests in `engine/src/tasks/weekly.rs` (overlaps, the floor line, the moves list) | `weekly` |
| error | `tests/e2e/us-35-weekly.sh` (without `agent:strategy` the steps run but the moves are withheld) | `report_withheld` |
| agent | `tests/repo/weekly-expectations.sh` (`/cashcast-weekly` lists the owner's 7 results in order; MoneyWiz is written without asking; nothing goes to Reminders or Calendar before the owner confirms; the results page comes before improvements; the last Sunday of a month points at `/cashcast-monthly`, the full-month sync) and `engine/src/core/cli.rs` `weekly_writes_reminders_only_after_the_owner_confirms`, `engine/src/tasks/weekly.rs` `the_last_sunday_of_a_month_is_the_monthly_full_month_session` | none |

## US-36: Track my citizenship paperwork privately on this Mac

- **As** a permanent resident in Canada, **I want** the citizenship steps, my presence day count and a guided application kept sealed on my own Mac, **so that** I know what is left and when I can apply, and my dates and ID numbers never go online.
- **Metric**: requirements whose official quote still matches the live page (`bin/cashcast paperwork sources --live`), and plain paperwork files on disk (`bin/cashcast paperwork doctor`). **Target**: every requirement OK or MANUAL (checked by hand); 0 plain files.
- **Also**: the guided application (`bin/cashcast citizenship`) judges the answers and each form screen. **Metric**: seeded defects caught on synthetic answers. **Target**: 10 of 10, 0 false fails. Collectors fill 95% or more of the facts from a full synthetic set of sources.
- Moved from sidequest US-26 on 2026-11-22 (decision 0017). The browser unlock is not ported: paperwork has no web route. Each test named below is checked to exist (`tests/repo/story-tests.sh`).

| Case | Test | Log event |
|---|---|---|
| happy: steps and facts | `tests/e2e/us-36-paperwork.sh` `us36_happy_steps_doctor_and_the_application_status`; `engine/tests/paperwork.rs` `steps_and_sources_need_no_state`, `every_requirement_cites_an_official_page_a_quote_and_a_day`, `the_online_steps_name_both_reasons_to_apply_on_paper`, `only_the_steps_of_the_chosen_way_to_apply_show`, `the_test_deadline_shows_only_while_the_test_is_to_do` | none (threat model T3) |
| happy: presence count | `engine/tests/paperwork.rs` `travel_days_count_as_in_canada`, `the_window_is_the_5_years_before_the_sign_day`, `days_before_pr_count_as_half_days_up_to_365`, `earliest_sign_day_moves_by_a_trips_full_days_away`, `the_day_count_comes_from_the_dates_only`, `one_day_short_reads_1_day`, `presence_exit_code_says_met_or_not` | none |
| happy: police certificates | `engine/tests/paperwork.rs` `a_stay_of_183_days_abroad_needs_a_police_certificate`, `the_police_rule_counts_the_day_you_left_and_came_back`, `the_police_rule_counts_only_the_4_years_since_age_18`, `a_long_multi_country_trip_can_be_not_needed_until_a_new_long_trip`; `engine/tests/citizenship.rs` `police_skips_origin_before_pr_but_not_after` | none |
| happy: progress and trips | `engine/tests/paperwork.rs` `progress_counts_done_and_not_needed_counts_in_neither`, `not_needed_sticks_only_where_it_can`, `not_needed_comes_back_when_the_rule_starts_to_apply`, `an_old_not_needed_on_a_step_everyone_needs_comes_back`, `trips_and_periods_are_removed_by_dates_once`, `remove_takes_the_trip_with_the_same_place`, `the_cli_removes_the_trip_with_no_country_when_the_owner_types_dash`, `a_mark_without_a_note_keeps_the_items_note` | none |
| happy: guided application | `engine/tests/citizenship.rs` `passes_the_synthetic_example`, `catches_each_seeded_defect`, `ready_answers_say_yes_and_exit_0`, `missing_answers_become_questions`, `early_sign_day_names_the_earliest_and_past_fails`, `older_than_55_needs_no_language_and_yes_text_counts`, `gaps_find_uncovered_days_and_present_runs_to_sign`, `screen_matches_other_formats_and_never_echoes`, `parsers_read_csv_months_mrz_and_pr_card`, `stays_join_into_trips_and_cra_reads_years`, `merge_keeps_the_owners_answers_and_refreshes_its_own`, `collect_all_fills_95_percent_sealed_and_prints_no_canary`, `restore_brings_back_an_older_draft_and_keeps_the_newer_one`, `template_never_writes_over_a_file`, `proofs_are_sealed_and_inlined_in_the_report` | none |
| happy: test practice | the "citizenship test practice" cases in `web/src/test/views.test.tsx` (112 questions with one right answer and a reason each, a 20-question mock test scored at 15, practice by topic, missed questions saved in the browser only; the view reads no paperwork data) | none |
| privacy | `engine/tests/paperwork.rs` `nothing_plaintext_on_disk_and_modes_are_tight`, `the_agent_view_is_redacted`, `the_agent_view_gives_away_no_date`, `agents_and_pipes_cannot_change_dates_try_sign_days_or_move_documents`, `private_values_are_typed_at_a_prompt_never_after_the_command`, `a_terminal_with_no_owner_present_gets_exit_2_and_no_private_value`, `saves_at_the_same_time_keep_every_change`, `a_live_writers_lock_is_waited_for`, `a_save_removes_only_its_own_lock`; `engine/tests/paperwork_vault.rs` `seal_then_open_round_trips`, `opens_a_sidequest_blob`, `write_command_never_replaces_an_item`; `engine/tests/citizenship.rs` `put_seals_owner_answers_and_removes_its_scratch_file`, `an_answers_file_others_can_read_fails`, `show_reveal_outside_a_terminal_shows_nothing`, `an_old_evidence_page_is_removed_by_the_next_run`; `tests/e2e/us-36-paperwork.sh` `us36_error_agents_cannot_set_private_values` | none |
| error | `engine/tests/paperwork.rs` `a_date_field_refuses_a_year_no_one_could_mean`, `bad_input_names_the_rule_not_the_value`, `a_tampered_or_swapped_file_is_refused`, `sources_live_flags_a_page_that_no_longer_says_what_we_cite`, `sources_live_lists_a_pdf_to_check_by_hand`, `page_text_drops_scripts_tags_and_entities`, `live_check_sends_curls_own_user_agent`, `a_lock_left_by_a_gone_writer_is_broken`, `doctor_finds_folders_that_lost_their_mode`, `doctor_warns_on_a_sealed_leftover_and_fails_on_a_plain_file`, `doctor_finds_a_plain_file_or_an_open_folder_at_any_depth`, `doctor_fails_on_links_and_hard_links`, `doctor_fails_when_the_paperwork_folder_is_a_link`, `doctor_warns_about_an_old_save_lock`, `doctor_on_a_new_user_makes_nothing`; `engine/tests/paperwork_vault.rs` `wrong_purpose_or_key_or_tamper_reads_nothing`; `engine/tests/citizenship.rs` `a_screen_field_that_differs_exits_1_and_never_echoes` | none |

## US-37: Use cashcast without MoneyWiz

- **As** a person in Canada who does not use MoneyWiz, **I want** cashcast to read my bank and card downloads, show my spending, a forecast and a plan, **so that** I get the whole app with only my bank sites and Claude.
- **Metric**: weekly steps that stop for a new person with only bank downloads (`bin/cashcast weekly --dry-run`, "Steps that stopped"). **Target**: 0.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-37-new-user-no-moneywiz.sh` (a fresh HOME with no MoneyWiz; RBC chequing and Tangerine card CSVs; import, spending, forecast, strategy; the weekly dry run skips MoneyWiz, cards, holdings and an unset sync with plain lines; no canary on disk) | `weekly` |
| error | `engine/tests/app_strategy_sections.rs` `spending_counts_salary_as_earned` (salary alone is income, so no false "spent more than you earned" task) | `strategy` |

## US-38: Buy groceries at the cheapest full basket

- **As** a person who orders groceries for delivery, **I want** every store price the agent reads kept on my computer, the best pack per 100 g/ml with a substitute, each store's total with its delivery fee, service fee and promo, and my grocery spend per month, **so that** I order from the cheapest store that has everything, without the agent searching every store again.
- **Metric**: stores ranked out of order by `grocery compare` (a store with a missing item above a full one, or a dearer full basket above a cheaper one) and free delivery or a promo given to a partial basket (`engine/tests/groceries.rs`). **Target**: 0 and 0. In use: the `grocery` event's `action` and `rows` (`compare`, `save`, `order`).

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-38-groceries.sh` (save, fee rules, best pack and substitute, compare full baskets first, stale prices, an order and spend per month, the database at mode 600; an older database imports and stays unchanged) and `engine/tests/groceries.rs` (price per 100 from labels and pack sizes, organic premium, promos) | `grocery` |
| error | `tests/e2e/us-38-groceries.sh` (orders withheld without `agent:strategy`; usage lines for compare without items, a bad fee, no fresh prices, a missing import file) | `report_withheld` |
| edge | `engine/tests/groceries.rs` (free delivery and a promo need a full basket; reading creates no database; an import twice makes no doubles) and `web/src/test/views.test.tsx` (Groceries view: spend, fees, rules, compare) | none |
| agent | `skills/grocery-cart/SKILL.md` and `evals/cases/grocery-cart.yaml` (fills carts, ranks by checkout total, never checks out) | none |

## US-39: Pay each bill with the card that earns the most

- **As** someone with subscriptions and bills on several cards and bank accounts, **I want** each recurring bill with the card that pays it now, the card that earns the most on it today (category, rate, cap left), and the billers that take no card or charge a fee flagged, plus one one-time reminder per switch I confirm, **so that** every bill earns the most cash back without me changing a biller that charges a fee.
- **Metric**: planted bills on a card that earns less that `cards bills` does not list as a switch, and fee or no-card billers it lists as a switch (`engine/tests/bills.rs`). **Target**: 0 and 0. In use: `report_shown` events for `cards` with `bills`, and ticked `bill-card-*` reminders.
- Tests named here are checked by `tests/repo/story-tests.sh`.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-39-bill-cards.sh` `us39_happy_lists_the_switch_and_its_reminder` and `engine/tests/bills.rs` `a_bill_on_a_card_that_earns_less_is_a_switch` `reminders_are_one_time_settings_tasks_for_switches_only` | `report_shown` |
| error | `tests/e2e/us-39-bill-cards.sh` `us39_error_withheld_without_consent` | `report_withheld` |
| edge | `engine/tests/bills.rs` `billers_that_refuse_cards_or_charge_a_fee_are_flagged_not_switched` `a_bill_on_its_best_card_stays` `stopped_series_and_one_off_charges_are_not_bills` `one_bill_in_two_files_is_one_line_on_the_wallet_card` `two_plans_of_one_biller_get_two_reminder_ids` `the_report_lists_every_bill_and_leaks_no_canary` `merchants_toml_flags_rent_tax_and_utilities` | none |
| agent | `skills/bill-cards/SKILL.md` (shows the switches on a private page, adds reminders only after the person confirms the list) and `evals/cases/bill-cards.yaml` | none |

## US-40: Download bank exports with no AI model on the bank pages

- **Hypothesis**: a grouped account page or a labelled card summary can
  provide a live reading when the account and its balance appear together.
  The grouped reader currently skips all balances and the card reader
  requires an amount heading.
- **Measurement**: in `fetchers`, run `heavy-run --browser node --test --test-concurrency=1 test/sites/cibc/cases.ts test/sites/wealthsimple/cases.ts`.
- **Success**: read every unambiguous fixture once, with zero mismatched
  accounts, zero inferred card signs and zero lost downloads.
- **Pivot**: reject any layout with even one ambiguous match. Preserve downloads
  and the independent verification requirement.
- **Anchor**: #325 and the US-40 same-account balance check.

A history-only download requires a separate balance check. Casa can export from Vaults without showing a total. An ambiguous or malformed total stops that script.

When a wallet card has no explicit MoneyWiz name, one exact export mapping can identify its CAD card account. The site balance must agree with the populated account on the read date. A conflict leaves the weekly check open. See `engine/tests/fetch_run.rs` and the [second source rules](scripted-downloads-plan.md).

The attended batch tests cover isolated sign-ins, partial completion, stale retries and simultaneous runs. A headed run is one plain Chrome process: one window, a tab per bank, in the kept profile with the password manager; a second batch reuses the window (`fetchers/test/one-window.test.ts`).
The download tests cover grouped account selection and the two-step CSV dialog. For CIBC the Quicken menu can load after each account selection. Test both form layouts in `fetchers/test/sites/cibc/cases.ts`.


- **As** someone whose agent runs the Sunday weekly, **I want** a script on my Mac to sign in to each bank, card and broker site I turn on, download the exports into my inbox and read the balances, while the agent sees only fixed words and counts, **so that** no AI model reads my bank pages and the transfer plan uses balances that match their own download.
- With `fetch.browser = owner` (off by default), the same scripts run in one new tab per bank of the owner's own Chrome, where the banks trust the device. The owner switches remote debugging on at `chrome://inspect/#remote-debugging`. No other tab is read, listed or navigated, and no URL or endpoint is printed. Your own downloads are not touched, and a run that saved no file never says `ok`. The run notices a finished sign-in in its own tab and goes on; you never confirm it in chat. Tests: `fetchers/test/owner-chrome.test.ts` (a stand-in Chrome with two foreign tabs that hold canary strings) and `engine/tests/fetch_run.rs` `owner_browser_runs_one_bank_as_a_batch_in_the_owners_chrome`. Live proof: banks downloaded out of 4 (decision 0022).
- A run stages bank files in `downloads/` in your private data folder. `bin/cashcast fetch downloads` lists, per bank, what was saved to the inbox, left over, or saved by Chrome itself (counts, sizes and times only). Tests: `engine/tests/fetch_run.rs` `a_run_stages_in_the_users_downloads_folder_and_the_command_reports_it` and `fetchers/test/shutdown.test.ts`.
- The TD card page's own Download opens a guarded address once. Only a file or the known dialog is used; anything else gets no click and a named gap. The live page behind it is not proven yet. Tests: `fetchers/test/sites/td/cases.ts` and `fetchers/test/money-guard.test.ts`.
- A service in `fetch.monthly` is downloaded once a month. The weekly asks for no sign-in until it is due and shows its last value with that date. Tests: `engine/tests/fetch_monthly.rs`.
- A partial Wealthsimple activity export keeps the files and leaves the gap
  open. `bin/cashcast fetch shape wealthsimple` shows a masked outline with
  counts of account boxes, files, unidentified accounts and duplicate names.
  The synthetic cases in `fetchers/test/sites/wealthsimple/cases.ts` check
  that the outline contains no canary text or account identifiers.
- Sun Life opens its member sign-in page directly. The public host root can return an error before sign-in.
- **Metric**: canary strings from the synthetic bank pages that reach any output, log or shape the agent can see (`fetchers/test/cli.test.ts` leak test, US-40 e2e), and page balances kept that disagree with their download (`engine/tests/fetch_run.rs`). **Target**: 0 and 0. In use: `fetch_run` events (`result`, `reason`, `verified`, `refused`) and the count of agent Chrome calls on finance sites in the weekly.
- Wealthsimple can export from the grouped dashboard without assuming which balance belongs to a profile.
- TD supports Accounts Overview and My Accounts. The latter uses individual summary rows. A card there is read as a size only, since its sign does not say owed or credit; the download's sign decides. A My Accounts heading alone cannot establish sign-in. See `fetchers/test/sites/td/cases.ts`.
- Tests named here are checked by `tests/repo/story-tests.sh`.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-40-scripted-fetch.sh` `us40_happy_downloads_and_keeps_balances_that_match` and `engine/tests/fetch_run.rs` `a_checked_balance_reaches_transfers_and_a_wrong_one_does_not` `transfers_use_todays_checked_balances_when_none_are_given` `investment_totals_are_recorded_and_crypto_keeps_its_unit` | `fetch_run` |
| error | `tests/e2e/us-40-scripted-fetch.sh` `us40_error_refuses_a_balance_that_does_not_match_and_needs_consent` and `engine/tests/fetch_run.rs` `a_page_balance_that_disagrees_with_its_download_is_refused` `a_stopped_run_names_the_fix_and_exits_4` `consent_setting_and_password_values_are_enforced` | `fetch_run` |
| edge | `engine/tests/fetch_run.rs` `a_script_that_breaks_its_contract_counts_as_stopped` `the_status_line_is_read_strictly` `each_bank_is_opt_in` `fetch_shape_prints_the_newest_masked_outline` `one_unlinked_account_with_one_left_over_gets_the_ready_line` `two_unlinked_accounts_show_both_digits_and_no_guess` `with_no_accounts_table_the_block_brings_its_heading` `a_linked_run_removes_the_old_link_file` `an_unsigned_td_card_takes_the_files_sign_owed_or_credit` and `fetchers/test/adapter.test.ts` (drift, unknown pop-up, signed-out session, HTML posing as QFX, blob PDF, real clicks, masked shape) | none |
| agent | `skills/fetch-exports/SKILL.md` and `skills/bank-balances/SKILL.md` (run `fetch run` first; open a site only for a service that is off or stopped, never to read a page `fetch run` covers) | none |

### US-35 investment strategy coverage

Weekly result 5 updates the private investment strategy for each enabled
profile, even when the forecast blocks investing. Guided reviews use the
Investment strategy section of Forecast. Only the comparison data gets a dated file. A preview leaves the previous
comparison date untouched. `tests/e2e/us-35-weekly.sh` verifies both paths and the
standalone refresh. `cargo test --manifest-path engine/Cargo.toml --lib investment_review`
checks ownership, exclusion of other owners' sales before calculating gains,
missing prices, adjusted units, scenario caps, private history, reserve dates before investing and balanced reallocations within each account.

A guided review has three successive critiques. The local engine shows the
liquidity limit, portfolio risk and timing alternatives even during a hold.
The strategy integration test checks the same staged dates on a repeat run,
a preview and the following week.

## US-41: Fix the category of each MoneyWiz row that needs a decision

The default review shows the groups in one stream. A direct link can still
select a single group. Preview prepares a batch. It never writes to MoneyWiz.
The review shows progress, the preview result and any failure where the
owner can see them. Only confirmation applies the reviewed batch. Keep
unresolved picks after a failed write. A successful write must identify
which decisions were saved and what remains.


- **As** the owner, **I want** one page that lists every MoneyWiz row whose category needs a decision (refunds filed under an income category, rows with no category, wrong-kind rows, own moves booked as plain rows, loans, outliers), with a suggestion and a one-line reason for each, **so that** I can fix them all with one pick per row and one confirmed batch instead of editing rows in MoneyWiz by hand.
- **Metric**: rows that still need a decision after a review (`moneywiz history --check` counts). **Target**: 0 in the groups the page lists. The page shows the left and done counts as you work.
- The Fix categories view (`web/src/views/FixCategories.tsx`) reads `GET /api/fix-categories` (the rows come from `moneywiz history --check --rows-json`, which only the web app's token may run). Rows you chose to leave alone do not come back. Each row carries its story, only in that private rows JSON (the `--check` text stays counts only): what happened in one sentence, up to 3 possible other sides (opposite sign, same amount, within 4 days, linked or not), up to 3 earlier rows with the same payee and the count per category, what each choice does to the totals, a suggestion with its reason (a move into a `[moneywiz.gift_accounts]` account suggests that category), the usual month and the biggest rows for the two outlier groups, and the purchase a refund may undo. Short facts show at once; the longer lists sit behind "Show more". "It is a transfer" is a real link: it stages `transfer_with` in the edits file, and `moneywiz edit` joins the row with its equal and opposite plain row in that account. The page names that other row (`other_gid`), so the writer uses exactly it and never a closer one. The deposit becomes a transfer deposit, and the plain withdrawal (`from_gid`) is rebuilt as the transfer's withdrawal side, which keeps its own day, text and ids. A partner in an untracked, gift or left-out account is never offered and is refused by the writer; the page will not stage a link without `other_gid`. Linking over a row that already has a pick replaces that pick (the page says so, and undo brings it back). With no such row, or one the writer cannot link, the edit is refused: the page shows the reason at that row (for any kind of pick), forgets the staged pick, and the row stays open. The pick is never remembered as accepted. Undo of a linked pair reopens both rows. "Review one by one" shows one row at a time with a counter ("12 of 106"), keys S (skip) and B (back), and a done line when every row of the group has an answer; "See all rows" goes back to the table. "Accept all N suggestions" first opens a preview (rows per category, then each row with a tick box): nothing is decided until "Use the N suggestions", and an unticked row stays open. Picks not yet applied are kept in this browser only, per person (a row fingerprint, never the row text); after a reload the page restores the picks whose row is unchanged and says how many it dropped because the row changed or left the list. Applying the batch forgets them. "Your decisions" lists every row and account you already answered (date, account, payee, amount, your reason and the day you decided; no id on screen). The engine read itself emits the decided rows (`decided_rows`, in no group) and the count of decisions whose row is gone from MoneyWiz (`decided_missing`); the page shows the list as `settled`, closed at first, newest decision first, 20 at a time with "Show more" and one search box, with the full count in the title. Accounts you left out or removed from the totals are listed too (`decided_accounts`). "Forget" asks first, then takes the saved line out of `[moneywiz.accepted_rows]` (`reopen` in the stage request) or out of the account tables (`reopen_accounts`); every other line and comment stays, and the row or account asks again. "Settled by the rules" is one line per group the rules already explain, with its count and reason; it has no Undo. The shared confirm dialog asks before an apply, a forget and a removal, and its button shows a loading state. For an account left out of net worth the page offers three different choices: "Count this account" (MoneyWiz edit), "Stop asking, keep its rows" (remembered; the rows still count) and "Remove from totals" (remembered in `[moneywiz.not_tracked]`; its rows stop counting in earned and spent; the dialog says how many rows leave). On a pair card (Transfers to check) a row with exactly one equal and opposite plain row in the pair's other account (within 4 days, same currency) shows "Link these two rows"; the payload line carries `join` (the exact rows) and `candidates`. With several candidates the card says so and offers no link. The link joins the batch like any other pick (same preview, refusal at the card line, and the category-goes warning). "Leave as is" only stops the question: the row counts as before. The header shows one number, what is left on this page; "Same answer for the other open rows" stays inside the group and counts open rows only. Tabs have short names and the group with the most one-click answers comes first.
- **One card at a time is the default view** (`web/src/views/FixCards.tsx`). "See all rows" opens the table below; "Decide one at a time" comes back. A card shows, with no click: the place in the group ("3 of 31") with a bar; a plain title ("$10.00 came into Chequing"); the weekday and date, the category now, who added the row and the memo; the bank's text (a known bank code also gets plain words, from one table); what probably happened; the money trail (this row, possible other sides, what they are linked to); this payee before; one recommendation with **Sure**, **Likely** or **Not sure** and the reason; then the options. Each option says what changes. Keys 1-9 pick, Enter takes the recommendation, S skips, B goes back, U undoes. A held key counts once. Enter alone deletes or moves nothing in the first 400 ms of a new card. One tap records the pick and shows the next card, with Undo. Nothing is written until the existing preview and apply; the bottom bar says "N decided, M left". The last card lists the picks. Easiest cards come first (Sure, Likely, Not sure). "Accept all N sure ones" opens the same preview list first.
- The card comes from the engine (`engine/src/moneywiz_fix_card.rs`, `story.card` in the private rows JSON; the money trail is the row, `story.others` and `card.partners`; a text that repeats is sent once in `card_texts`, and the card holds its index), so the page and an agent read one answer. Its rules, in order:

| Kind | When | Recommends | Confidence |
|---|---|---|---|
| `proven-transfer` | the engine proved the pair | link | Sure |
| `refund-match` | a refund with its purchase | the purchase's category | Sure |
| `already-linked-here` | a same-amount row is already a transfer into this account | delete this second copy when a bank file holds the linked row and not this one, else decide later | Likely, or Not sure |
| `linked-elsewhere` | a same-amount row is already a transfer with a third account | move the link here (bank file here, none there), delete this second copy (the reverse), else decide later | Likely, or Not sure |
| `unusually-big` | an outlier row or month | "this is real" | Likely with this payee in the category before, else Not sure |
| `one-other-side` | one plain opposite row in another account | link | Likely |
| `several-other-sides` | more than one | decide later | Not sure |
| `rule` | a cashcast rule suggests a category | that category | Sure with 3 or more earlier rows, 4 of 5 alike, else Likely |
| `usual-payee` | most earlier rows from this payee share a category | that category | as above |
| `refund-no-purchase`, `mixed-payee`, `unknown` | nothing settles it | decide later; the reason names the fact that would | Not sure |

  "Leave as is" stays an option, but it is never the recommendation for a row that the evidence says is counted wrongly, or for a row nothing settles: it stops the question and keeps the total. "No bank row" counts as proof of absence only when that account's files cover the day and 3 days on each side. Two statements join into one covered period only when they touch, overlap or leave at most 3 days between them; equal balances further apart prove nothing about the gap. A row the sync matched (same or other cents, any day in the match window) is never called absent (`engine/src/moneywiz_absence.rs`; tests `engine/tests/moneywiz_absence.rs`).
- **Delete this second copy** stages `delete = true` with the row's `gid` and `copy_of`, the row that stays. It is offered only with that bank proof, is never Sure and is never in "Accept all". `moneywiz edit` computes the same proof again at preview and at apply, and refuses the delete when it no longer holds. A delete you write by hand has no `copy_of` and works as before. A delete or moved link kept in the browser shows again only while the row's card still offers it. The preview and the batch line say how many rows are deleted.
- **Move the link here** fixes a transfer linked to the wrong account. It stages `relink_from` with the three row ids. `moneywiz edit` refuses it unless: same amount with the opposite sign, same currency, within 4 days, this row is plain, all three ids match, a bank file holds this row, and the other account's files cover the day and hold no such row. A row you accepted or a balance check settled is left as it is. The writer (Core Data) turns this row into the transfer's deposit, keeps its payee and tags, and removes the false one. The card never offers it for an investment or forex account or a row with a holding, the preview refuses it, and so does the writer. A writer refusal names the edits file row, so the page marks that row and keeps the other picks. Test: `engine/tests/moneywiz_relink_writer.rs` (macOS only, so the Linux CI does not run it).

  `linked-elsewhere` with bank proof on one side wins over a usual category, "This is real" and another open side. An outlier row that its covered bank files do not show is never "This is real": the card says decide later. Without that proof, `linked-elsewhere` and `already-linked-here` are skipped when a rule or a strong payee history already answers. A row whose card says delete or move is in no "Accept all", in the cards or the table. Tests: `engine/tests/moneywiz_history.rs` (the decision card), `web/src/test/fixcards.test.tsx`.
- Each row shows what the owner needs to decide without opening MoneyWiz: the full date with its year ("Mar 4, 2024"), account, payee (and memo), amount with currency, the category now, why it was flagged (the group's reason), the suggestion with its reason, and for a pair or a refund the matched row (its date, account, payee and amount). The group header shows the item count and the year range. A **Year** filter and a **Sort by date** menu narrow the table. The table draws 50 rows at first and "Show 50 more" draws the next 50, so a group of 2,000 rows paints at once. A loading state shows from the first moment.
- The engine read behind the page takes seconds (it reads the exports to tell which rows a bank backs). It is kept in the process-scope read cache for up to an hour, keyed on the person, the day, the engine build, MoneyWiz's database and write-ahead files, the inbox's file names, sizes and times (nothing in them is read) and `cashcast.toml`. A new MoneyWiz write, export, decision or day reads again. A failed read is never kept. Tests: `engine/tests/web_fix.rs` `the_slow_read_is_kept_until_moneywiz_the_inbox_or_the_config_changes`, `engine/tests/fix_categories_speed.rs` (6,000 synthetic rows), `web/src/test/fixcategories.test.tsx` (detail, year filter, sort, paging, first paint).
- Picks: a category (type to filter the tree), the suggestion, "not a refund", "it is a transfer" (pick the other account), "leave as is", and "same for all rows with this payee". Keys: arrows move, Enter accepts the suggestion, C opens the picker, L, N, T, U.
- Both the card and the table offer **New category**. New paths are staged once per batch. **Transfer options** distinguishes a matching row from a gift received for investing or a transfer to an untracked investment. See [the MoneyWiz playbook](../connectors/playbooks/moneywiz.md#picking-categories-and-transfers).
- Picks queue in the page. **Preview changes** saves the category picks as `inbox/moneywiz-edits.toml` (`POST /api/fix-categories/stage`, one `[[row]]` with `set_category` per pick) and runs `moneywiz edit --dry-run`. The file holds exactly the picks the page shows. Each preview replaces it. A pick you undo or change after a preview, and a reload, empty it until the next preview. A preview that a later pick overtook is thrown away. The batch box counts every staged edit: category changes, transfer links, deletes and moved links each on their own line. A stage without `replace` (another caller) keeps the earlier picks. Apply is bound to its preview: the stage reply carries a `digest`, and `moneywiz edit --expect-edits <digest>` changes nothing when a file is missing, empty or different (a second tab, a reload, a late write); the picks stay and ask for a new preview. While Apply runs, picks, Undo and Preview are locked. **Back up and apply** confirms the listed changes once and runs the same `moneywiz edit` an agent runs (backup first, then "Verified N of N"). The page shows the backup folder for undo.
- `moneywiz edits --fixes` settles refund, wrong-kind and no-category rows when one answer fits (`engine/src/moneywiz_refund_fix.rs`); the rest carry a `held` reason in the rows JSON that the page can show.
- Group-level decisions settle many rows with one pick: an account MoneyWiz leaves out of net worth (count it: a MoneyWiz change through `moneywiz edit --accounts-file`; "stop asking, keep its rows": remembered in `[moneywiz.accepted_accounts]`, rows still count; "remove from totals": `[moneywiz.not_tracked]`, rows leave earned and spent; an account declared not in use in `[moneywiz.out_of_scope]` or with no row for 180 days needs no question: see [outliers and accounts](moneywiz-outliers.md)). A large bank-backed row from a payee that usually has that category is explained, not asked, a whole outlier month ("this is real"), a pair of rows that look like one move ("yes, one transfer" or "no, two separate rows"), and "accept all suggestions" for refunds. The header shows the same "N items need a decision" count as `moneywiz history --check`.
- Remembered decisions live in `[moneywiz.accepted_rows]` in `cashcast.toml`: the MoneyWiz row GID, then `YYYY-MM-DD: reason`. They are written only after the apply works. "It is a transfer" is remembered the same way and does not change MoneyWiz yet: the edit path cannot turn a plain row into a transfer.
- **Transfers to check** is one more group in the page. It lists each own-account pair that the statistics check cannot settle ("own-account transfer pairs that do not net to zero") as a card: why it is open (the check's own reason), and each row with its day, account, amount, bank text, the check's MoneyWiz trace and the MoneyWiz row it links to. The rows come from `GET /api/open-transfers` (owner token only). The one action, **Leave as it is**, runs `moneywiz leave-transfer --pair "A / B"` through the action registry (the page asks for the confirm; an agent asks in chat). It writes one line in `[statistics.accepted]` of `cashcast.toml` with the pair's gap, row count and months, so the check counts one pair less. **Undo** (`--undo`) removes the line. Nothing is written to MoneyWiz. A new row or another month no longer matches the line, and the card comes back. The page shows what the server says: a pair left earlier still shows after a reload, with Undo. A pair the owner wrote by hand in `[statistics.accepted]` is never overwritten or undone (the page shows its note, no button). A pair with no left-over rows (only a small fee gap) cannot be left: the command says so and exits non-zero. `--dry-run` saves nothing. The save writes a temporary file and renames it, under a lock, so a crash or two fast clicks cannot lose an entry. `moneywiz transfers` lists the pairs for an agent: pair, months, row counts and the reason, never a row, a day, an amount or bank text.
- A saved bank file is read through its account, not its file name, in two checks. (1) A duplicate group whose rows the import dropped (the account's own bank file covers those days) is settled only when that own file holds the same number of rows with that day and amount (its text may differ) and MoneyWiz holds that number too; the reason reads "the account's own bank file and MoneyWiz hold each row". MoneyWiz alone is no proof, because the sync copies each bank row it reads. With fewer rows in the own file it stays open and says "the account's own file has 1 row where this file has 2"; with no own file for the day it stays open. The balance proof still decides every other group. (2) A transfer pair whose other half sits in a saved file that `[accounts]` excludes closes when `[moneywiz.export_aliases]` declares that file an alias of the pair's other account (the alias may name the bank's account; `[moneywiz.accounts]` joins it to the MoneyWiz name the pair uses, so the alias line stays as the sync needs it): the row is proof, it is counted nowhere, and it never counts twice. Without the alias line the pair stays open and the reason names the one line to add (`"td-credit-accountactivity*" = "TD Credit"`), and shows the account or "a saved TD Credit file", never the file id.
- **Pass-through money** is off until `[moneywiz.pass_through] accounts = ["<account>"]` names an account you hold for someone else (such as a relative's investment account). Money that comes in from outside and goes on to that account within 14 days is neither earned nor spent: both rows leave earned, spent, the category totals and the forecast history and backtest. It matches an equal deposit and move out. A move out also counts when your own bank file for the held account shows it: a withdrawal with no transfer partner and an equal deposit in that account's file, in the same currency within 3 days, with exactly one candidate on each side (two candidates decide nothing and ask once). It nets two deposits that make one move, one deposit that makes two moves, or a move smaller than its deposit (the kept part is a gift received) only when each deposit is a gift by its category: a sale or a refund that happens to fit is never hidden. Two moves that fit the same two deposits, or two deposits that fit the same two moves, decide nothing for either. Own moves in between stay transfers. Two possible deposits, a deposit that is not a gift, a move larger than its deposit (the extra part), a move with no deposit, or a move more than 14 days after the deposit decide nothing: the rows stay as they are and the weekly status asks once ("Money moved to an account you hold for someone else"). The check line "Passed through, not yours: N rows" counts the rows and never names an account. When the rule is set but that account has no file, one plain line says "No file for the account you hold for someone else" instead of staying silent. MoneyWiz is not changed: its deposit stays an income row and its move out stays as it is; only cashcast's totals leave them out.
- The view never replaces an edits file you wrote: it replaces only a file whose first line it wrote itself.
- Tests named here are checked by `tests/repo/story-tests.sh`.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-41-fix-categories.sh` `us41_happy_picks_become_an_edits_file_and_a_remembered_decision` and `engine/tests/web_fix.rs` `stage_writes_the_edits_file_and_remembers_left_alone_rows` `remembered_rows_do_not_come_back_in_the_list` | none |
| error | `tests/e2e/us-41-fix-categories.sh` `us41_error_needs_the_token_never_overwrites_and_keeps_rows_out_of_output` and `engine/tests/web_fix.rs` `the_endpoints_need_the_token_and_the_loopback_host` `stage_never_overwrites_an_edits_file_the_owner_already_has` | none |
| transfers | `engine/tests/open_transfers.rs` `leave_saves_the_entry_the_check_reads_and_the_count_drops_by_one` `undo_takes_the_entry_back_and_the_pair_counts_again` `a_new_row_or_another_month_brings_the_card_back` `the_report_names_pair_months_rows_and_reason_and_no_single_row` `the_cli_prints_no_row_and_saves_and_undoes_the_same_entry` `dry_run_saves_nothing_and_says_what_it_would_do` `an_entry_the_owner_wrote_is_never_overwritten_and_undo_refuses_other_keys` `fast_saves_of_different_pairs_lose_no_entry` `without_the_agent_consent_the_cli_withholds_the_list` and `web/src/test/fixcategories.test.tsx` (Transfers to check) | none |
| edge | `engine/tests/web_fix.rs` `stage_writes_an_accounts_file_and_remembers_accounts_left_out` `a_remembered_account_is_listed_back_and_hidden_from_the_account_list` `stage_replaces_its_own_earlier_file_so_a_second_preview_works` `stage_writes_exactly_the_picks_it_is_given` `stage_keeps_earlier_picks_that_are_not_applied_yet` `stage_returns_a_digest_that_changes_with_the_file` `stage_refuses_a_page_delete_with_no_reason` `stage_keeps_the_existing_accepted_rows_and_comments` `stage_refuses_a_pick_with_no_category_or_an_unknown_field` `stage_writes_a_delete_and_a_moved_link_with_their_exact_rows` `stage_refuses_a_delete_or_a_move_that_does_not_name_its_rows` and `engine/tests/moneywiz.rs` `edits_refuses_a_file_that_is_not_the_previewed_one` and `web/src/test/fixcategories.test.tsx` | none |

## US-42: Read the weekly report and the strategy in the local app

- **Hypothesis**: separate dated statement obligations, optional credit targets
  and unresolved transfer records so a partial review answers what needs attention.
  Show each card’s scheduled amount, manual shortfall and optional extra in
  every weekly and monthly session. Never count the same payment twice.
- **Measurement**: `cd web && pnpm test weekly-top fixcategories` and
  `cargo test --manifest-path engine/Cargo.toml --test web_reports` from the repo root.
- **Success**: show all current bill facts in the held review. Zero double counts, stale or
  unverified instructions, presumed autopay, or unrelated transfers shown as one gap.
- **Pivot**: one incorrect instruction or inferred match blocks release.
- **Anchor**: US-41 and US-42. See `Weekly.tsx` and `FixCategories.tsx`.

- **As** the owner, **I want** the weekly report, the strategy and the forecast as pages of the local web app, rendered from my data when I open them, **so that** no agent hand-builds an HTML file and the page cannot say "done" when the data says otherwise.
- **Metric**: weekly sync checks that read as pass while their value was not read (`engine/tests/web_reports.rs`). **Target**: 0. In use: `report_shown` events for `weekly`.
- The Weekly view (`#/weekly`, `GET /api/weekly?user=&week=`) opens with the sync status: one computed line ("Weekly sync: finished" only when every check passes; otherwise "not finished, N of M checks pass", in a warning style) a glance row (N of M pass, how many checks need you and how many the agent, when it was read), one card per open check (what is wrong in one line, the count, who does the next step, one button; a check that names items shows one small card per item, largest gap first, each with **Decide this one** and **Copy**, and **Copy all** on the check) and the passed checks as one closed line per group ("20 of 20 pass", the oldest read day; Downloads lists one line per bank). A group with an open check says "4 of 5 pass, 1 open" and links to that card; an open check is never inside a closed fold. Then Today, the rest of the week, what changed, improvements, MoneyWiz, cards, forecast, investments and RRSP, open items with steps, and how the review was checked. A week picker shows once there is more than one week. A past week shows its notes and the numbers stored when its run started, and says live numbers are not kept for past weeks. Today and This week are short lists (when, the action in bold; Why and Plan B fold). Today holds the transfer plan table (from, to, amount, by when, why). MoneyWiz holds a table of each account against its bank (MoneyWiz, bank, difference, last export day) and one line, "N items need a decision", that links to Fix categories (the same number as the status check). The page opens with the last good report of the week at once, under "Read at HH:MM, refreshing…" (`GET /api/weekly-kept`, kept in `data/weekly-last-WEEK.json`); a read from another day also shows its date; "Older data, read at HH:MM. Refreshing…" when the MoneyWiz file, an export, the config, the profile or the engine build changed after it was read; its checks say they were measured at that time, not now. With none kept, the profile's text parts (today, rest of the week, changes, improvements; `GET /api/weekly-text`) show first. The fresh report then replaces the kept one in place, without moving the page. The status table paints first (`GET /api/weekly-status`) while the rest loads. Slow reads are kept until MoneyWiz, the inbox or the config changes (an hour at most); **Refresh** reads them again. "Print or save as PDF" opens a print style sheet.
- The section menu of a report is one sticky row that marks the section on screen. Checks that are not finished show first; passed checks are folded under one line.
- Forecast combines month-end cash, net worth and the monthly amount to invest on one CAD chart. Plan ahead (`#/forecast?section=plan`) compares a temporary scenario. Investment strategy (`#/forecast?section=strategy`, `GET /api/strategy?user=`) checks holds and five-day account evidence before showing decisions. A failed refresh hides the prior strategy. Existing `#/plan` and `#/strategy` links focus the corresponding heading. Holdings stays available at `#/holdings` under Records.
- `bin/cashcast weekly --status [--json]` prints the same status. `bin/cashcast weekly` prints the link to open and writes no standalone file (`weekly.standalone_file` is off by default; files written earlier stay; `config set weekly.standalone_file true` restores it).
- The agent's weekly text lives in `[[weekly_notes]]` in the private profile (`profile/profile.example.toml`). Numbers are never written there.
- Guided reviews set `CASHCAST_GUIDED_UI=1` for the session's commands.
  This keeps the handoff in Cashcast even when standalone exports are enabled.
  It leaves the saved preference unchanged. Monthly review in `#/review`
  checks current evidence automatically. These checks grant no approval.
- The baseline (`data/weekly-baseline.json`) is stored by a real `weekly` run, never a dry run. A stored baseline that is mostly unread is replaced by a read with a smaller share unread. A file that does not parse is kept as `weekly-baseline.json.bad`, and the new file is written beside it and renamed. The Sunday weekly check "Rows needing a category decision" and the other slow reads are cleared by a stage or an action.
- Status honesty: the forecast and the backtest are two checks, and each counts only a run that ended ok. The download checks list every service that has an export, is turned on in `fetch.scripts` or has a recorded balance, and name the real rule ("newest row or saved file within N days"; the value gives both the newest row and the day the file was saved, so a Pass never shows a value outside its target); a service with no export is open with the cause "no export in the inbox". A live balance counts as read when `fetch run` wrote it or when the API store (`api balances`, `api record`) holds it this week; the row says "API read" and its day, and shows no amount. The statistics check says its cause in one sentence ("5 transfer pairs and 1 duplicate group need a look.") and lists each open item as data: a short title, the months, the number of rows, the gap, one plain sentence per reason, what you have to answer, and a link to that pair on Fix categories (`#/fixcategories?group=transfers-to-check&pair=A%20%2F%20B` opens the group and marks the pair); `weekly --status` prints one line per item; information lines (rows converted to the base currency, accounts with a guessed class, split candidates, rows passed through another account) never count. The Reminders check is open until Calendar has synced too ("Calendar never synced"). The five-day check is unknown when the list of investment accounts cannot be built; it never falls back to dates typed in `account_checks`. The CLI never borrows the running app's token: the transfer read runs only with the web app's own token.
- Tests named here are checked by `tests/repo/story-tests.sh`.

| Case | Test | Log event |
|---|---|---|
| happy: every section, week picker, stale actions, five-day check | `engine/tests/web_reports.rs` `weekly_report_has_every_section_and_leads_with_today`, `weekly_week_picker_lists_weeks_and_a_past_week_shows_its_own_notes`, `weekly_actions_from_an_earlier_day_are_flagged_stale`, `weekly_five_day_check_marks_old_dates_for_refresh`, `strategy_payload_keeps_sections_warnings_and_the_saved_plan` | `report_shown` |
| happy: status line | `engine/tests/web_reports.rs` `status_says_finished_only_when_every_check_passes`, `the_baseline_is_taken_once_a_week_and_shown_next_to_the_value_now`, `the_cli_line_and_the_ui_read_one_source`; `web/src/test/views.test.tsx` "says finished, in the finished style, when every check passes" | `report_shown` |
| happy: standalone file setting and link | `engine/tests/web_reports.rs` `the_standalone_file_default_is_off`, `the_weekly_link_names_the_deep_link_and_never_holds_a_token`; `tests/e2e/us-42-local-reports.sh` `us42_happy_status_matches_between_cli_and_web` | none |
| happy: transfer rows, account rows, past week, kept reads | `engine/tests/web_reports.rs` `the_transfer_plan_becomes_rows_with_from_to_amount_day_and_reason`, `no_transfers_needed_gives_no_rows`, `moneywiz_accounts_become_rows_with_both_balances_and_the_difference`, `a_past_week_shows_its_stored_baseline_and_no_live_numbers`, `a_heavy_read_is_kept_for_a_short_time_and_a_refresh_runs_it_again`; `web/src/test/views.test.tsx` "shows the transfer plan as a table with its own header in Today", "shows each MoneyWiz account against the bank, and the category count as a link", "a past week shows its stored numbers, no live numbers, and says so", "prints, and Refresh asks for a fresh read and shows a busy state" | none |
| happy: the status reads MoneyWiz in process; one category number; five-day lists every plan account | `engine/tests/web_reports.rs` `the_status_reads_the_bank_sync_in_process_not_through_a_web_only_command`, `the_category_count_is_the_number_the_fix_categories_header_shows`, `statistics_check_items_count_items_not_rows`, `five_day_lists_every_account_the_plan_lists_and_names_the_cause_of_each_gap`, `coverage_is_the_moneywiz_coverage_since_line_not_the_bank_sync_percent` | none |
| error: every open or unknown check names its cause and next step | `engine/tests/web_reports.rs` `every_open_or_unknown_check_names_its_cause_and_its_next_step` | none |
| error: a failed run, a missing export, a missing Calendar state, an unread account list and a missing token never pass | `engine/tests/web_reports.rs` `forecast_and_backtest_each_need_their_own_ok_run`, `a_service_with_a_balance_but_no_export_is_open_and_the_label_names_the_real_target`, `reminders_with_no_calendar_state_is_not_a_pass`, `five_day_is_unknown_when_the_account_list_cannot_be_built`, `the_engine_read_needs_the_apps_own_token_and_never_borrows_one`, `a_successful_stage_clears_the_kept_reads`, `a_dry_run_stores_no_baseline`, `a_baseline_of_mostly_unread_values_is_replaced_by_a_better_one_not_kept_all_week`, `a_damaged_baseline_file_is_kept_as_bad_not_overwritten`, `a_live_balance_read_through_an_api_counts_as_read_and_says_so`, `the_statistics_check_names_each_item_with_a_next_step`; `web/src/test/views.test.tsx` "names each item of a check with its count and its next step" | none |
| privacy | `engine/tests/web_reports.rs` `report_routes_need_the_token_and_the_loopback_host`, `reports_serve_under_a_csp_that_loads_nothing_from_the_internet`; `web/src/test/a11y.test.tsx` "the report views request no external URL" | none |
| error: open or unread never passes | `engine/tests/web_reports.rs` `status_says_not_finished_while_one_check_is_open`, `an_unknown_or_blocked_check_is_never_a_pass`, `the_payload_status_never_passes_what_it_could_not_read`, `consent_ending_within_seven_days_is_an_open_check`; `web/src/test/views.test.tsx` "says not finished, in the warning style, while one check is open", "shows an unknown check as Unknown with its reason, never as Pass" | none |

## US-43: Compare a job in two cities

- **As** someone weighing a job in another city or country, **I want** what I would save in a year after tax and living costs, as a range, with the pay that breaks even and what blocks the move, **so that** a bigger salary does not decide it for me.
- **Metric**: tax totals that differ from an independent calculation by more than US$1, private pay rows that reach an agent without consent, and job facts stored in cashcast (`engine/tests/jobs.rs`, US-43 e2e). **Target**: 0, 0 and 0. In use: `report_shown` events for `jobs`.
- `bin/cashcast jobs compare` gets pay and work permit facts from careerbrew ([decision 0021](decisions/0021-job-facts-live-in-careerbrew.md)) and compares them with your own job in `[job]` of `profile.toml`. `--pay N --city C` compares one offer without careerbrew. It needs `agent:strategy` for agents.
- Tests named here are checked by `tests/repo/story-tests.sh`.

| Case | Test | Log event |
|---|---|---|
| happy | `tests/e2e/us-43-job-compare.sh` `us43_happy_compares_my_job_with_the_other_city` and `engine/tests/jobs.rs` `us_tax_totals_match_an_independent_calculation` `the_report_answers_first_and_ends_with_the_sources` `your_job_from_the_profile_replaces_the_tax_model` `your_job_can_give_total_pay_with_stock` `a_job_pay_that_is_not_above_zero_is_an_error` `one_offer_is_compared_with_your_job` `a_market_home_row_compares_low_with_low_and_high_with_high` | `report_shown` |
| error | `tests/e2e/us-43-job-compare.sh` `us43_error_withheld_without_consent_and_says_what_is_missing` and `engine/tests/jobs.rs` `missing_rent_or_spending_says_how_to_fix_it` `an_unknown_role_lists_the_roles_on_file` `a_missing_or_failing_careerbrew_says_what_to_do` `a_reply_with_another_schema_names_both_versions` `a_slow_careerbrew_is_stopped` | `report_withheld` |
| edge | `engine/tests/jobs.rs` `a_range_that_crosses_zero_names_no_winner` `company_rows_pair_by_company_and_never_join_the_market` `a_row_with_no_partner_at_home_is_listed_with_its_savings` `a_private_row_is_marked_and_never_the_other_side` `a_private_permit_note_or_currency_never_shows_its_text` `careerbrew_rows_reach_the_report_and_private_ones_without_their_free_text` `public_data_holds_no_job_facts` | none |
| agent | `skills/job-compare/SKILL.md` (asked what a job elsewhere would save, the agent runs `jobs compare`) | none |

## US-44: See my net worth by month, and why to trust it

- **As** a person planning to invest, **I want** my expected net worth for each coming month, what to invest, the assumptions behind it and how the forecast is learning, **so that** I can judge the numbers instead of trusting them.
- **Metric**: months that break `net worth = cash + investments + crypto - debts`, ranges printed that were not computed, and assumption rows without a source or a "how sure". **Target**: 0, 0 and 0. In use: `report_shown` events for `forecast`.
- The Forecast view leads with net worth by month: one sentence, a chart (expected line, 80 % range, "do nothing" line), then a table. Assumptions sit under the chart, open. "How the forecast is learning" shows the method, the last decision, past misses and the policy score. Component tests: `web/src/test/networth.test.tsx`.

| Case | Test | Log event |
|---|---|---|
| happy | `web/src/test/networth.test.tsx` "leads with one sentence, the planning-numbers line, assumptions open and the table" | `report_shown` |
| error | `web/src/test/networth.test.tsx` "no-net-total: says why, shows no chart or table" | none |
| edge | `web/src/test/networth.test.tsx` "is absent", "no range", "0 matured" and "a rollback is stated in words" | none |
