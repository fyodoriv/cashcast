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

- **One forecast chart.** `web/src/ForecastFan.tsx` aligns month-end cash, net worth and monthly investment amounts by month on one CAD scale. Hide series to rescale. Isolate net worth to compare keeping new money in cash. A missing month stays empty. The tooltip and monthly table show exact amounts. A spending scenario adds a comparison for the investment amount. Cash and net worth still show the saved forecast.
- **Keyboard and screen readers.** Tab to the chart, then use the left and right arrow keys to move by month. Focus shows the same tooltip as hover. Each series button reports whether it is selected. Forecast by month lists the amounts in CAD.
- **Honest numbers.** Money is right-aligned with tabular figures. Negatives carry a minus sign and red. A month under the cash floor (but above zero) is amber. Markdown tables right-align columns that hold only amounts or rates.
- **Phone navigation.** The bottom bar opens Home, Weekly, Review (monthly) and Forecast. Open Forecast for Plan ahead and Investment strategy. Find Holdings under Records in More. Escape closes More and restores focus. Tables scroll inside their card.
- **Follow system appearance.** The app and standalone HTML reports share `web/src/palette.css`. Each color has a light and dark value. Declare both schemes in the head. Native controls, charts and open views switch with the system. Print uses the light palette. Reports embed the CSS so they work offline. Regenerate older reports to update their styles.
- **Home.** Open a review or strategy directly. Read warnings, overdue work or the next task, then the totals and cash chart.

## Review journeys

- **Session progress.** Weekly and Monthly open with one timeline. Label a step in progress only while Cashcast is reading data or running that step. Show completed reads, questions, remaining work and any holds. Keep the count of passed and open checks separate from the Reminders and Calendar sync status. Show one spinner and elapsed time in the active row. Disable its links until the read finishes. Each Needs input control opens the relevant step. After the read, open Report data for the completed stages.
- **Weekly.** Keep the last report on screen during a read, a session run, a failed refresh and at day rollover, under one dated line. Show payment instructions only from a report whose payment and account checks all passed. They read "Do now" only for a live read of today and of the present inputs. Otherwise they read "Listed at HH:MM", as of their date, under the warning not to pay, transfer or invest. Use approved records and current provider reads to check bank facts automatically. Show unresolved facts as holds with the next check. A new run keeps the displayed report and labels it. Read again when the run finishes, even if it started and ended between polls. The archive picker may use early week labels. Never show a saved live preview. Show the full 14-section menu only when current checks pass and the payment decisions and action dates are current. Offer the completed forecast separately. An investment hold opens its dated evidence for review. Keep proposed investments and their calendar hidden until every dated account check of the read passes and all investment holds clear. Verified payment decisions use their own checks.
- **Shared report cache.** Weekly, Monthly and Forecast share one live report and its plan in memory for the active person. A visit shows the entry at once and checks the server revision. A new revision, run, day or shell plan reads again and replaces the data in place. Another person or saved week gets its own entry. Only the Refresh button asks the engine to drop its caches, and it asks for a new plan too. An earlier read counts no progress step as done, on Weekly and Monthly. Kept plan and weekly copies of different days still show, marked as earlier. Every page built from the kept plan carries the same warning line. An incomplete report never replaces a complete copy, on screen or on disk. An earlier read keeps its proposed actions and verified accounts, labelled "Listed at HH:MM. Check again first." and "verified at that read". Data from a failed or unverified read stays labelled and is never current. Show the read time. A new report revision also clears the unsaved spending scenario.
- **Questions.** Reserve input for sign-in, permission, decisions only the owner can make and required approvals. Return from a category decision to its original link. Never request a manual bank lookup or status entry. A validated Covered or No action decision must match today and the exact card subject. It describes the review status only. Verify the posting and available chequing funds independently. Prepare both local Apple previews automatically. Show the changes and get explicit approval in chat before syncing Reminders or Calendar.
- **Saved weeks.** Label both saved action headings with their original week. Keep the archive picker mounted and focused across week changes. Preserve unrelated link options. Keep the list of weeks only for the active person in this mounted report.
- **Monthly.** Resolve the standard checks from the same dated records as Weekly. Show completed checks together. Separate missing evidence from decisions that require input. Give each decision a working link. No manual checkmarks are needed. Weekly accepts 99% coverage and zero missing bank records. Monthly requires exact matching totals from today's check, even when the displayed percentage rounds to 100%. Link unmatched rows to Bank sync. Unknown counts keep reconciliation open. Refresh the evidence after a change. Keep the last report on screen, and keep instructions hidden during an incomplete check.
- **Corrections.** Identify the payee and bank evidence before suggesting a label. Keep uncertain matches explicit. Preserve per-person picks, preview and confirmation. Reload the plan after a successful change.
- **Transfer decisions.** Weekly checks each imported pair against the current saved decision. Leave removes a matching pair from the open list on the next read. Undo brings it back. A new import reopens the pair if its gap, row count or months change. Other warnings stay visible.
- **Forecast.** Look for a cash shortfall first. Use Plan ahead to test changes against the saved forecast. The engine sends a separate `investmentFloor` when it must also protect excluded cash. Apply that floor before reserving later bills. The cash limit is a ceiling. Follow the adjacent link to check holds before acting. A scenario does not change that limit. Keep amounts with missing inputs unknown. Show tasks even when forecast months are missing.
- **Strategy.** The investment review is part of Forecast. Existing Plan ahead and Investment strategy bookmarks focus the matching heading. A refresh or failed read keeps prior results, under a line that says when they were read. Show holds and dated account checks before decisions. Withhold actions and dated steps for stale decisions, failed checks and active holds. Keep the saved plan and reference comparisons separate from the current forecast limit. Show cents on a fractional limit. Surplus before future costs is not a spending recommendation.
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

### Repeated category decisions (#340)

- **Hypothesis** — Preserving the MoneyWiz row ID through preview, apply and undo keeps separate purchases with identical descriptions, dates and amounts independent.
- **Measurement** — Run `cargo test --manifest-path engine/Cargo.toml --locked --test web_fix`, the Fix categories view tests and a fresh category review after applying a choice.
- **Success** — Two identical looking purchases keep both decisions. Replacing or forgetting one changes exactly one. Zero verified choices return after reload.
- **Pivot** — Stop on one wrong match, discarded draft or repeated question. Keep ambiguous older choices open for review.
- **Anchor** — The owner view identifies each transaction by its MoneyWiz ID. The row resolver can reject indistinguishable edits without an ID.

### Automatic monthly review (#340)

- **Hypothesis** — Reusing current review evidence will eliminate manual checkmarks while keeping genuine gaps visible in both reviews.
- **Measurement** — Run the Monthly and Weekly view tests and `heavy-run --browser node web/harness/session.mjs` with fresh, incomplete and changed evidence.
- **Success** — Zero required acknowledgments for the eight standard checks. Zero completed reviews or payment instructions from stale or incomplete records. Both views agree after refresh.
- **Pivot** — Reject the change on one false completion, actionable dead end or stale result after a revision.
- **Anchor** — MonthlyReview reads the same current report revision and bank history as Weekly.

### Monthly review order (US-08)

- **Hypothesis** — Showing progress and owner decisions before the card table makes the next step visible even when payment checks are on hold.
- **Measurement** — Run `cd web && heavy-run pnpm exec vitest run src/test/monthly-review.test.tsx` and compare the order on the monthly page.
- **Success** — In 1 of 1 reviews with decisions and card evidence, the timeline comes first, then decisions, then all card evidence.
- **Pivot** — Stop on one missing timeline, decision or card, or one out-of-order section.
- **Anchor** — US-08 and the monthly review test for incomplete payment checks.

### Prior savings evidence (US-14)

- **Hypothesis** — When one savings account in MoneyWiz spans two bank accounts, checking both sides of each earlier transfer will verify history without importing the earlier account.
- **Measurement** — Run `heavy-run cargo test --manifest-path engine/Cargo.toml --test moneywiz prior_savings`. Compare coverage and the sync plan with and without the earlier export rule.
- **Success** — All unique, reciprocal transfers with exact cents, currency and bank dates match. Zero false matches, duplicate bank rows, balance changes or new sync actions.
- **Pivot** — Keep history open if one ambiguous, missing, stale or unrelated row passes, or if one sync decision changes.
- **Anchor** — US-14 and `moneywiz_coverage::transfer_pairs`. A linked account needs independent evidence on the receiving side.

### Confirmed gifts on linked deposits (US-14)

- **Hypothesis** — MoneyWiz can link unrelated amounts. Checking an owner's dated confirmation against one exact deposit will separate a gift from the linked withdrawal in reports.
- **Measurement** — Run `heavy-run cargo test --manifest-path engine/Cargo.toml --test moneywiz_history confirmed_investment_gift`. Compare period totals, transfer checks and excluded counts before and after confirmation.
- **Success** — One gift for one exact match. Zero changes to earnings, spending, the source ledger or the unrelated withdrawal. Zero private labels or notes in output.
- **Pivot** — Stop on one ambiguous or unconfirmed match, missing withdrawal, leaked label or duplicated amount.
- **Anchor** — US-14, `moneywiz_history::classify` and the one-sided treatment of outside investments.

### Card payment repairs alone (US-14)

- **Hypothesis** — A repair limited to proven payments from chequing to a card will link the right rows without repricing investments or saving unrelated edits.
- **Measurement** — Run `heavy-run cargo test --manifest-path engine/Cargo.toml --test moneywiz --lib card_payments_only`. Check the synthetic writer plan, pending edit refusals, account types and the copy proof before apply.
- **Success** — One join per uniquely bank-backed payment. Zero unrelated writes, accepted conflicts, or saves without an unchanged proof from a successful copy test that day.
- **Pivot** — Stop on one unproven or unrelated operation, a changed preview accepted for writing, or any existing transfer safety check bypassed.
- **Anchor** — US-14 Rule 1, the Core Data copy verification and the separate investment price planner in moneywiz edits.

### Transfer evidence totals (#340)

- **Hypothesis** — A report that shows both rows of one transfer must not add either row a second time from the link.
- **Measurement** — Run the Fix categories transfer card tests and compare the live gap to the bank rows after reload.
- **Success** — Zero double-counted rows, including repeated amounts, and zero changes to correctly counted one-sided links.
- **Pivot** — Reject the calculation on a single inflated total or a lost distinct purchase.
- **Anchor** — The open transfer response carries both bank lines and their linked MoneyWiz evidence.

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

## Transfer description evidence (US-41)

- **Hypothesis** Showing the source of each description helps people spot a wrong transfer link. The current trace loses the bank wording for a MoneyWiz entry.
- **Measurement** Run `cargo test --manifest-path engine/Cargo.toml --test moneywiz transfer_description` and `cd web && pnpm exec vitest run src/test/fixcategories.test.tsx`.
- **Success** One unique issuer match shows one bank description. Ambiguous or missing matches show zero issuer descriptions. Reopening shows identical evidence with zero ledger writes and zero CLI canary leaks.
- **Pivot** Withhold the description if any false match or leak occurs.
- **Anchor** [US-41](user-stories.md), the private open transfers view and the existing MoneyWiz sync pairs.

### Wrong links between two real moves (US-41)

- **Hypothesis** — Moving a proven wrong link to its true partner removes the false income row and closes the statistics item, with no balance change.
- **Measurement** — Run `heavy-run cargo test --manifest-path engine/Cargo.toml split_link`, then `bin/cashcast moneywiz edit --fixes --copy-only` and `bin/cashcast weekly --status`.
- **Success** — Every planned change reads back. Zero account balances change. The next preview finds zero links to separate. The statistics item count goes from 1 to 0.
- **Pivot** — Stop on one changed balance, one ambiguous row that moves, or a second run that finds more work.
- **Anchor** — US-41, decision 0007 and issue #194.

### Compact CIBC account rows (US-40)

- **Hypothesis** — Reading the account number beside its linked heading and the amount in the same row will restore balances when CIBC omits the Balance label.
- **Measurement** — Run `cd fetchers && heavy-run --browser node --test test/sites/cibc/cases.ts` against synthetic accounts, reordered downloads and lookalike rows.
- **Success** — Three of three expected balances retain their own last four digits. Zero false matches, inferred card signs, leaked account numbers or lost downloads.
- **Pivot** — Reject the fallback on one mismatched or ambiguous amount, lost file or failed existing CIBC case.
- **Anchor** — US-40 and the existing grouped CIBC tests require separate evidence for each balance.

### Delayed account digits (US-40)

- **Hypothesis** — An account button can appear before its digits. Waiting for those digits will recover the bank balance and name the export using the same evidence.
- **Measurement** — In `fetchers`, run `heavy-run --browser node --test test/sites/wealthsimple/cases.ts`. Delay only the synthetic account digits. Check both balances, export names and the existing missing and conflicting digit tests.
- **Success** — Two exact balances and two correctly named exports in the delayed case. Zero accepted missing or conflicting account endings. Zero unsigned cards treated as signed.
- **Pivot** — Stop if the delayed case does not reproduce, one unsafe read passes, or any existing Wealthsimple test regresses.
- **Anchor** — US-40, the own-page reader and the masked account-details outline.

### Card payments in a statement gap (US-14)

- **Hypothesis** — The sync leaves rows around a missing statement alone. A separate check of both issuer records can verify genuine payments without changing the sync plan.
- **Measurement** — Run `heavy-run cargo test --manifest-path engine/Cargo.toml --test moneywiz gap_card`, then compare the edit preview, transfer review and history coverage.
- **Success** — Verify both bank legs of every unique fixture payment. Produce zero joins for missing, competing, pending, corrected, conflicting or unrelated entries. Preserve all row counts and balances on a copy and propose zero duplicate repairs.
- **Pivot** — Stop on one false match, changed balance or lost row. Report the failed check when the evidence is incomplete.
- **Anchor** — US-14, the sync exclusion in `moneywiz::plan_unchecked` and the one-sided card rule in `moneywiz_auto_settle::card_payments`.
