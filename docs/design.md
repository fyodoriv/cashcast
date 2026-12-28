# Web app design

The web app (`web/`) borrows proven patterns from the best personal-finance
apps, mixes them, and fixes their known weak spots. It adds no features for
this: every element shows data the API already serves.

## What we learned from

| App | Pattern we use | Where |
|---|---|---|
| YNAB (2025 remodel) | A **Home** "command center" first: alerts, priorities, month-ahead progress. A grouped, compact sidebar. | Home view, sidebar |
| Monarch Money | A forward **cash-flow projection** of the balance. Recurring items colored by status: blue upcoming, amber off-plan. | the shared chart; blue date pills, amber when overdue |
| Copilot Money | A calm canvas with **semantic money colors**: green in, red out or below zero, blue to invest, amber pending. Large tabular numbers. | color tokens in `web/src/palette.css`, KPI tiles |
| ProjectionLab | **Milestones on the projection**: dated events marked on the chart itself. | dots on months with tasks (Plan ahead) |
| Wealthfront Path | **Live what-if**: sliders that redraw the projection at once. | the what-if control redraws the chart, with the plan before the change dashed |
| Lunch Money | **Hide empty rows**, and show what is over the limit in red. | quiet months collapse to one line; negatives in red |

## How we improve on them

- **One chart everywhere.** Home, Forecast and Plan ahead share `web/src/Chart.tsx`. It draws a line with its area to zero, turns red below zero, and adds optional bars, a dashed cash floor, a dashed baseline and task markers. Each app above draws its charts differently from view to view.
- **Keyboard and screen readers.** Every month in a chart is a focus stop, and focus shows the same tooltip as hover. The chart has an `aria-label`.
- **Honest numbers.** Money is right-aligned with tabular figures. Negatives carry a minus sign and red. A month under the cash floor (but above zero) is amber. Markdown tables right-align columns that hold only amounts or rates.
- **Phone navigation.** The bottom bar opens Home, Weekly, Review (monthly) and Forecast. More has every view, including Plan ahead. Escape closes More and restores focus. Tables scroll inside their card.
- **Follow system appearance.** The app and standalone HTML reports share `web/src/palette.css`. Each color has a light and dark value. Declare both schemes in the head. Native controls, charts and open views switch with the system. Print uses the light palette. Reports embed the CSS so they work offline. Regenerate older reports to update their styles.
- **Home.** Open a review or strategy directly. Read warnings, overdue work or the next task, then the totals and cash chart.

## Review journeys

- **Weekly.** One action list serves both the early read and the full report. Keep failed checks and investment holds visible. The phone section picker groups all 14 destinations under four headings. A wide screen moves five common destinations out of the picker into direct links. A past week shows only saved information. Date the saved action headings and use archive labels in its menu. Only the latest report without an explicit week uses a cached live preview. If a dated report is slow or fails, keep its old payment instructions off screen. Keep the week picker mounted and focused when a user switches weeks, even during the first read. Preserve other link options. Keep the list of weeks only for the person shown in the mounted report.
- **Monthly.** Check signals first. Each of the eight standard checks links to a supporting page. Use Back to resume at the same link. Opening a check never marks it complete. If the checklist format changes, show the complete source text.
- **Corrections.** Identify the payee and bank evidence before suggesting a label. Keep uncertain matches explicit. Preserve per-person picks, preview and confirmation. Reload the plan after a successful change.
- **Forecast.** Look for a cash shortfall first. Use Plan ahead to test changes against the saved forecast. The engine sends a separate `investmentFloor` when it must also protect excluded cash. Apply that floor before reserving later bills. The cash limit is a ceiling. Follow the adjacent link to check holds before acting. A scenario does not change that limit. Keep amounts with missing inputs unknown. Show tasks even when forecast months are missing.
- **Strategy.** Offer one navigation entry for the report. Net total, cash and investing, and tax still open directly from saved links. Give each section a question and a next step. Check dated evidence and holds before actions. If a refresh fails, label the previous evidence and actions until a successful retry. Repeat the warning at the affected weekly and strategy jump targets. Separate the saved plan and reference comparisons from today's forecast limit. Show cents on a fractional limit. Surplus before future costs is not a spending recommendation.
- **Print.** Open supporting report details for printing. Restore their previous state afterward.

Install dependencies with `pnpm --dir web install --frozen-lockfile` and `pnpm --dir fetchers install --frozen-lockfile`. Run `pnpm --dir web test` for the route, report, forecast and correction journeys. Run `scripts/browser-queue.sh node web/harness/session.mjs` from the repository root with web and fetcher dependencies installed. It starts a temporary loopback Vite server, supplies synthetic API responses and checks both themes in Chromium. It covers active holds, unavailable reports, failed refreshes, all eight monthly return links, all fourteen weekly jumps, saved weeks and forecast alignment. Count the visible shortcuts and the picker as separate controls.

For a manual pass, run `pnpm --dir web dev --host 127.0.0.1` and append `/harness/weekly.html` or `/harness/fixcards.html` to the local address. These standalone harnesses use test data. Check both system appearances at 390 and 1440 pixels. Use the automated session check above for Monthly review. In the standalone harnesses, switch sections by keyboard, change appearance with a pick staged, and print with a mix of open and closed sections.

### Saved weeks (#338)

- **Hypothesis** — A reader who jumps past the date banner can still tell which week a saved action belongs to.
- **Measurement** — Run `scripts/browser-queue.sh node web/harness/session.mjs` and `pnpm --dir web exec vitest run src/test/views.test.tsx`.
- **Success** — Two dated action headings, six working archive destinations and no live payment block or current action heading. Restore all 14 live destinations on return.
- **Pivot** — Rework the archive menu if one jump loses focus or a current heading survives the switch.
- **Anchor** — `PastBody` in `web/src/views/Weekly.tsx` shares live labels even after its warning scrolls off screen.

### Guided session in Cashcast (#340)

The weekly and monthly workflows can leave the owner with a separate saved page and no working route to a decision. Keep the full session inside Cashcast. Keep independent checks moving while a decision needs the owner.

- **Hypothesis** — Opening the live app, keeping decision links near the session summary and separating confirmed actions from checks will let a reader finish the review without losing their place or using stale instructions.
- **Measurement** — Run the weekly workflow regression, web unit tests, browser session journey and full repository gate. Open a synthetic session through the local app.
- **Success** — One live session, zero custom HTML handoffs, all fourteen weekly destinations and eight monthly links reachable, zero unverified payment instructions, zero private links in logs. Keep the forecast and strategy reachable throughout.
- **Pivot** — Stop the affected action for one stale decision, lost link or possible disclosure. Keep independent work moving and reproduce the issue with synthetic inputs.
- **Anchor** — docs/design.md review journeys, commands/cashcast-weekly.md and commands/cashcast-monthly.md.

### Guided category cleanup (#340)

- **Hypothesis** — Asking about each shared parent once, with a choice of the exact branch to rename, removes the need for manual file or database edits.
- **Measurement** — Run `cargo test --manifest-path engine/Cargo.toml --test moneywiz_categories` and `pnpm --dir web test` with synthetic duplicate parents, children and pending suggestions.
- **Success** — One question per independent conflict, zero changes to another branch, zero new duplicate paths, all reviewed changes reversible, and zero manual file instructions in Categories.
- **Pivot** — Refuse a change on one ambiguous identity, stale selection or failed rollback check.
- **Anchor** — The path collapse in `moneywiz_categories::Tree::from` prevents `Categories.tsx` from selecting a specific entry.

### Category origins and safe links (#340)

- **Hypothesis** — Requiring every path segment and type to exist before sending a link will stop new accidental income or expense copies. Creation history and transaction examples will distinguish imports from an intentional category.
- **Measurement** — Run the MoneyWiz link and category tests, the US-14 browser story and the guided category tests. Count evidenced additions and unresolved copies in the local category report.
- **Success** — Zero links with missing or ambiguous type evidence, zero raw transaction examples in the CLI, zero assignments to the wrong branch and zero unverified deletions.
- **Pivot** — Keep an item open on one uncertain creator, conflicting assignment, split or missing undo. Use a verified exact category or leave a new row for classification.
- **Anchor** — The MoneyWiz link contract in `moneywiz::link_category` and the applied category migration record in decision 0012.

### Balance adjustments and automatic checks (#340)

- **Hypothesis** — Using the MoneyWiz transaction type will remove balance corrections from spending and questions. Current bank facts will remove manual status prompts.
- **Measurement** — Run `heavy-run cargo test --manifest-path engine/Cargo.toml --locked --test moneywiz --test moneywiz_history balance_adjustment`, the weekly automatic route tests and the weekly UI tests.
- **Success** — Zero corrections counted as purchases, income, transfers or category evidence. Preserve every balance and same-name purchase. Zero manual bank questions and zero instructions based on missing evidence.
- **Pivot** — Stop on one changed balance, false exclusion, stale instruction or request to transcribe a bank fact.
- **Anchor** — MoneyWiz model 48 defines ReconcileTransaction. The weekly report distinguishes payment decisions from balance reads.

### Outside investment flows and fee labels (#340)

- **Hypothesis** — Explicit outside investment choices should stay out of spending and earnings. Matching whole fee words should stop unrelated categories from becoming fee reminders.
- **Measurement** — Run `heavy-run cargo test --manifest-path engine/Cargo.toml --locked --lib` and compare the strategy and reminder previews with the category rollup.
- **Success** — Zero designated outside flows in spending or earned income, zero fee matches inside longer words, all real fee test cases retained, no balance drift.
- **Pivot** — Reconsider on one incorrect direction, misclassified purchase, missing real fee or altered balance.
- **Anchor** — The one-sided transfer contract in moneywiz_history::outside_investment and the category rollup in summarize::classify.

## Hallmark system (2026-11-01)

The web app follows the Hallmark design skill at **restyle** depth: the layout above stays, the system changed.

- `web/src/tokens.css` holds the Hallmark scale (spacing, type, motion) and maps its colour names to the brand tokens in `styles.css`. `web/src/base.css` holds the Hallmark base rules.
- Spacing uses `var(--space-*)` only (a 4px scale). Type uses `var(--text-*)`; no text under 14px.
- Labels, table heads and nav titles are sentence case and untracked. No middle-dot meta strings, no arrows glued to link text, no dashes in copy.
- Every control has hover, `:active` and `:focus-visible` states, and a 44px touch target.
- Check: `node ~/.claude/skills/hallmark/scripts/sloplint.mjs web/src --genre modern-minimal --scope app` must print 0 FAIL. The stamp on line 1 of `styles.css` records the system and any waiver.

## Rules for new views

1. Start with a `page-head`: an `h2`, plus a one-line `lead` saying what the view answers.
2. Put content in `panel` cards. Use `cards`/`card` for clickable KPI tiles.
3. Use `money()`, `sign()` and `compact()` from `web/src/format.ts`, and the `num` class for amounts.
4. Use `TaskList` for any list of dated tasks, and `Chart` for anything over months.
5. Check the view at 1440px, at 390px and in dark mode before merging.

## Sources

- YNAB, "The Great YNAB Remodel": https://www.ynab.com/whats-new/the-great-ynab-remodel
- YNAB, "The new design is rad": https://www.ynab.com/the-new-design-is-rad-ynab-theme-updates
- YNAB, spaces in the mobile app: https://support.ynab.com/en_us/spaces-in-the-mobile-app-S1iIZQoqgg.md
- Monarch, recurring bills and subscriptions: https://www.monarchmoney.com/whats-new/track-recurring-bills-and-subscriptions
- Rob Berger, Monarch Money review: https://robberger.com/monarch-money-review/
- Blake Crosley, Copilot Money design guide: https://blakecrosley.com/fr/guides/design/copilot-money
- Copilot Money for web: https://help.copilot.money/en/articles/11780342-copilot-money-for-web
- ProjectionLab, milestones: https://projectionlab.com/blog/milestones
- Wealthfront, introducing Path: https://www.wealthfront.com/blog/introducing-path/
- Lunch Money, calendar: https://lunchmoney.app/features/calendar/
- Lunch Money, budget page: https://support.lunchmoney.app/guides/budgeting/step-3-navigating-the-budget-page

The sandbox could not open these pages directly, so this table rests on search
summaries of them. Copilot's colors come from a third-party teardown, not from
Copilot itself.

Last checked: 2026-10-19
