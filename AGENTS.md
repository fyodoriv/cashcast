# Agent rules for cashcast

## Start here

cashcast is a private, local-first financial assistant for people in Canada.
It covers:

- the cash forecast (the original cashcast)
- a money strategy: cash back, credit, reserve, tax, investing, payments, budget and alternatives
- a local TypeScript web app (`web/`, `bin/cashcast web`), the main view, with plan-ahead
- a monthly review
- one Apple Reminders list per user
- connectors for 18 services
- a sourced knowledge base

Each person's data lives in `private/users/<name>/` and never leaves the
computer without their consent.

- Canonical branch: `main`.
- Read this file, then only the doc the routing table names.
- `CLAUDE.md` holds `@AGENTS.md`.
- Docs map: [`docs/README.md`](docs/README.md).
- Read [`docs/VISION.md`](docs/VISION.md) before you propose a feature.

**Starting the app for a user:** on `/cashcast-start`, "start cashcast", or a
request for a forecast or strategy, follow `.claude/skills/cashcast/SKILL.md`
from Step 0. This works in any agent.

## Commands

Run from the repo root. See [Commands](docs/agent-reference.md#commands) for setup, tests and delivery checks.

## Where to change what

Use the [routing table](docs/agent-reference.md#where-to-change-what) to find the files, tests and docs for your change.

## Rules

1. **Privacy first.** Never open, read, search, print, copy or upload anything
   in a user's `inbox/`, `downloads/`, `data/`, `out/` or `docs/` (`private/inbox|downloads|data|out|docs` and
   `private/users/*/inbox|downloads|data|out|docs`). Learn about data only from
   `bin/cashcast` output. Never open a user's `paperwork/` folder or any
   `.sqv` file: a separate app reads them.
2. You may read and edit a user's `profile.toml` and `cashcast.toml`. Never
   edit `consent.toml` or `.env`: only the owner grants consent and stores tokens.
3. When `bin/cashcast` says a report was withheld, tell the user the
   `consent grant` command to run themselves. Never work around the gate.
4. `bin/cashcast first-error` prints one raw row. Run it only with the user's
   explicit OK. It also needs the `agent:raw-row` scope.
5. Never commit anything from `private/`. Never put amounts, balances,
   account names, payees, employers or tokens in code, tests, fixtures,
   commits, memory or notes. Tests use synthetic data with canary strings.
6. Actions by risk: `read` → do it; `settings` → ask the user to confirm the
   exact change in chat before the final click; `money` → never do it
   (it becomes a reminder for the user). Never type passwords or 2FA codes.
7. `engine/src/export.rs`, `ofx.rs`, `pdf.rs` (with `pdf/etrade.rs`), `ledger.rs`, `moneywiz.rs` and `moneywiz_edit.rs` are the only code that
   reads raw rows. API clients save downloads unparsed into the inbox. Only
   `engine/moneywiz-writer` writes the MoneyWiz database, through Core Data and
   never raw SQL (decision 0007).
8. Every new format, detector, section or connector needs a test (the leak
   tests fail if a canary reaches any output).
9. Keep `.gitignore` an allowlist: every new top-level path needs a `!` line.
10. Fix with `check.sh changed`; run `scripts/check.sh` once per commit; show its output.
    A bug fix starts with a failing test.
11. Each change updates its docs in the same PR (see `## Docs upkeep`).
12. Facts in `knowledge/` need a source and dates. Mark unverified numbers
    `confidence = "estimate"`.
13. Agentfile: `Agentfile.yaml` declares this repo's agent needs. Preview with
    `agentbrew sync --dry-run`, apply with `agentbrew sync`. Generated
    per-agent files are outputs. Edit skill sources, never installed mirrors.
14. Track work in [GitHub Issues](https://github.com/fyodoriv/cashcast/issues). Keep a stable ID and the
    pre-registered Hypothesis, Measurement, Success, Pivot and Anchor. Add a
    P0–P3 priority label, link blocking issues and close issues when done.
    Check all text for private data before posting.
15. **A UI with more than one view is built in TypeScript** (`web/`); Rust keeps the logic
    and serve JSON. No Notion integration (decision 0005).
16. **Public repo.** The code is public; data never is. `scripts/public-readiness.sh`
    must pass (it runs in the gate and in CI). Never weaken a check in it to make
    a change pass: fix the change, or add a synthetic value to
    `config/public-readiness-allow.txt` (`SECURITY.md`, "Allowed exceptions").
17. **Report problems upstream.** When cashcast fails, surprises you, or could
    clearly work better, offer once to report it using the `report-upstream` skill. See
    [Report problems and ideas](CONTRIBUTING.md#report-problems-and-ideas). Post only after a yes.

Use [manual start and sync](docs/agent-reference.md) only at the owner’s request.
Never install or re-enable the retired default LaunchAgent.

## Attended refreshes

For a weekly or monthly session, follow `commands/cashcast-weekly.md` or
`commands/cashcast-monthly.md` and the full interactive session in
`.claude/skills/cashcast/SKILL.md`. Use `CASHCAST_GUIDED_UI=1` for session
commands. Use only the Cashcast UI. Never create or share custom HTML.
Investigate every transaction and category gap. Ask about all remaining
decisions and keep independent checks moving in parallel. Finish with
dated owner actions, the forecast and the investment strategy.

Use weekly step 0b for one Playwright batch. Concurrent CLI runs would race on the same balance store. Check the result for each provider before retrying it.

## Gotchas

For category review, a generic ledger label can hide a merchant in the bank
export. Use the private review in weekly step 2d. A processor match is a clue
only. Keep merchant evidence out of counts, logs and committed examples.

When the owner corrects the weekly workflow, update its source skill and regression check during that session. Keep personal answers private.

For weekly reports, apply `skills/bank-balances/SKILL.md` while signed in. The transfer scenario can exceed a dated paydown or duplicate autopay. Check each decision against the task list before sharing.

Check the [dated fixes](docs/agent-reference.md#gotchas) before troubleshooting.

## Cloud sessions

A cloud session cannot reach the owner's Mac, data or accounts. When the rest of
a goal needs them (a real export, the MoneyWiz app, a consent grant), do not wait
or keep asking:

1. Push the work to the session branch.
2. File each unfinished item in GitHub Issues, with its steps on the Mac and
   the pre-registered fields. Keep all private data out of the issue.
3. Stop with one short message: what is done, and which task ids are left.

## Delivery

- Branch: `feat/…`, `fix/…`, `docs/…` from `main`. Conventional commits.
- Gate: `scripts/check.sh` green, plus `bash …/check-setup.sh . --profile assistant --strict`.
- PR body: `## Summary` (2–3 sentences: why), `## Details`, `## Docs`, a
  validation transcript, and the agent footer.
- Merge on green CI with a squash merge, then delete the branch.

## Docs upkeep

A behavior change updates its doc in the same PR (routing table above). A
gotcha that cost time gets a dated row in [Gotchas](docs/agent-reference.md#gotchas) or becomes a test.
New `docs/*.md` files get a row in [`docs/README.md`](docs/README.md);
`scripts/check-docs.sh` enforces it.

### Investment review

Keep unresolved weekly evidence in the private strategy's `weekly_hold`
list. Each entry has a title and dated text. Revisit each on refresh. Remove
resolved entries only after reconciling the underlying balances and dates.

Give each dated decision an action, a reason and a conditional Plan B.
Reconcile available evidence before asking the owner for missing facts.

Keep the contribution comparison tied to the same payroll and income
assumptions as the detailed tax calculation. Leave warnings visible when
grouping supporting tables in Cashcast.

Use `skills/money-strategy/references/investment-plan.md` for both a direct
revision and weekly result 5. Check the strategy text before any CLI save
message. Later optimizer output is separate from the plan.

Check forecast and import status before presenting results in the app.
Use `bin/cashcast invest-plan` for a
standalone refresh. Read only its consent-gated output. Keep goals and account labels
in the private profile. Write complete paragraphs for goals, family plans, retirement and refunds. Separate advice tables with headings so each keeps its own header. Resolve wallet adjustments before grouping holdings.
Reuse the same strategy in weekly result 5. Only aggregate
snapshots get dates. Project the reserve from forecast opening cash plus net flows.
Keep the dated action calendar in the private profile. Verify completed steps
before retiring them. Revisit expired dates without replaying old instructions.
A later dip delays the sustained date. Exclude unverified outside cash from
the investment gate. Scope reshuffle groups to one account and check their totals. Keep the original roadmap date on weekly refreshes. Distinguish sale proceeds
before costs from spendable cash and compare both payroll assumptions.
Test both a blocked forecast and a subsequent review with `scripts/e2e.sh us-35`.

### Investment review verification
Apply the five-calendar-day rule in skills/money-strategy/references/investment-plan.md
before every investment check. Never use a download date as a quote or position date.

For the guided review, follow skills/money-strategy/references/weekly-reports.md.
Check both dates and links with the two-week US-35 fixture. A scheduled
clean checkout must load the same report workflow as the interactive run.

Use synthetic funds for the three weekly reinvestment checks. Run the
`investment_review` filter on the engine library and `app_strategy_sections`.
Verify that preview and rerun dates stay fixed. Keep judge feedback sanitized
and separate from rule output. Never treat a scenario as a pending order.
