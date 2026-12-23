# Tasks

Format: [tasks.md](https://github.com/tasksmd/tasks.md). Remove a task block when it is done.
Every task carries Hypothesis, Measurement, Success, Pivot, and Anchor before work starts.
Privacy: never put amounts, balances, account names, payees or employer names in a task.
Every new tracked path needs a `!` line in the allowlist `.gitignore`.

## P1

- [ ] Scotiabank "account 2" step can time out on a slow machine
  - **ID**: scotiabank-account-step-slow-machine
  - **Tags**: fetchers, scotiabank, flaky
  - **Details**: Hosted check `fetchers` failed once on PR 137 in the test "a page that never goes
    idle, and an empty account, cost seconds, not minutes" (`stopped`, step `account 2`, reason
    `drift`, about 75 s with a 60 s step limit). Reproduced locally on 2026-12-22: 1 failure in 19
    runs of that one test with 10 busy cores (same result line). Not yet pinpointed: the step has
    four waits that can use the whole step limit (the account link click, the first `see`, the
    menu item after the Download click, and the `got`/`none` race after the Quicken click). Next
    step: log the elapsed time at each of the four waits (temporary, not committed) and run the
    test 20 times in CI, not on the shared Mac. The likely fix is to retry a menu click that the
    page swallowed while it was still starting, not to raise the limit.
  - **Files**: `fetchers/src/sites/scotiabank.ts`, `fetchers/test/sites/scotiabank/cases.ts`
  - **Acceptance**: 20 runs of the test in a row pass in a CI loop
  - **Hypothesis**: a swallowed first click on the Download menu leaves the step waiting for the
    whole limit; one retry after 5 s removes it
  - **Measurement**: a CI job that loops the one test 20 times
  - **Success**: 0 failures in 20 runs
  - **Pivot**: if it still fails, the fault is the `got`/`none` race; start the heading wait after
    the click returns
  - **Anchor**: the run log of PR 137, the local loop of 19 runs
- [ ] The Weekly page data sections give one line of answer, then at most five rows
  - **ID**: weekly-data-sections
  - **Tags**: web, weekly, ux
  - **Details**: Found 2026-12-22 (owner: "this is difficult to navigate"). Lane W2 builds
    MoneyWiz, Cards, Forecast, Investing, Transfers, Budgets, Open items and Checked as
    components in `web/src/views/weekly/data/`. Each starts with a mark and one line of answer,
    shows needs first, and folds the finished rows with their count. A problem, a hold, a stale
    number or an open check never sits in a closed fold. Lane W1 wires them into `Weekly.tsx`.
  - **Files**: `web/src/views/weekly/data/`, `web/src/styles.css`
  - **Acceptance**: each section has an answer line and a mark; at most five fine rows show;
    stale numbers say "old" with their age; phone rows are cards; axe is clean
  - **Hypothesis**: one line of answer per section plus folded fine rows makes the page scannable
  - **Measurement**: on a synthetic report of real size (32 checks, 30 passed), page height at
    1440 px and words visible before any click, `fix/weekly-menu` against this branch
  - **Success**: height at least 50 % lower, every open item visible without a click, axe clean
  - **Pivot**: if the height falls under 25 %, change the order of the sections, not the spacing
  - **Anchor**: Nielsen Norman Group, progressive disclosure


- [ ] Settle refund, wrong-kind and no-category rows in `moneywiz edits --fixes`
  - **ID**: moneywiz-auto-refunds
  - **Tags**: moneywiz, fix-categories, engine, tests
  - **Details**: Lane B of the "automate every fix" goal (2026-12-22). `moneywiz history --check`
    already names a category for refund-in-income rows; nothing applies it. New rule file
    `engine/src/moneywiz_refund_fix.rs`. Acts only when one answer fits: a refund moves to the
    category of the one earlier purchase with the same payee, amount and account, or of all earlier
    purchases of that payee when they share one category. A no-category row takes the category that
    every other row with the same payee text has (same kind of money). A wrong-kind row follows the
    same two rules. Everything else is held with a plain reason (card payment, cash back or
    statement credit, no earlier purchase, several categories, refund larger than any purchase,
    loan category). The reason goes into the rows JSON (`held`) and counts per reason print in
    `history --check` and the `edits --fixes` preview.
  - **Files**: `engine/src/moneywiz_refund_fix.rs`, `engine/tests/moneywiz_auto_refunds.rs`,
    `engine/src/moneywiz_history.rs`, `engine/src/main.rs`, `docs/agent-reference.md`
  - **Acceptance**: each rule has a test where it acts, one per hold reason, and a second run plans
    nothing; a category set by hand (decided row, planned edit) is never replaced
  - **Hypothesis**: the rules settle most of the 44 open refund, no-category and wrong-kind rows
    without the owner
  - **Measurement**: `moneywiz history --check` row count in those three groups, before and after one
    `moneywiz edits --fixes` plus writer run (the owner runs it on real data)
  - **Success**: at least 30 of the 44 rows leave the three groups; every row left has a named hold reason
  - **Pivot**: if fewer than 15 rows settle, the payee text is too noisy: add the bank's text for
    each row to the match, or stop and ask the owner for payee aliases
  - **Anchor**: Fellegi and Sunter, "A theory for record linkage" (1969): act on a match only when
    one candidate fits, else send the pair to review

- [ ] The top of the Weekly page is scannable in one minute
  - **ID**: weekly-top-scannable
  - **Tags**: web, weekly, ux
  - **Details**: Owner, 2026-12-22: "this is difficult to navigate", "group passes so that they become
    easier to glance over". Lane W1 of two (W2 owns `web/src/views/weekly/data/`). Passed checks fold into
    one line per group (Downloads: one line per bank); a glance header says finished or not, N of M, who
    must act and when it was read; open checks are cards (one line, count, who, one button); Today and
    This week are short lists with Why and Plan B folded. A problem, hold, stale number or open check is
    never inside a closed fold.
  - **Files**: `web/src/views/Weekly.tsx`, `web/src/views/weekly/top/`, `web/src/styles.css` (`wt-` block)
  - **Acceptance**: every open check is visible without a click; each group line states its result
    ("20 of 20 pass"); prints with folds open; axe clean; works at 360 px, dark and Reduce motion
  - **Hypothesis**: grouping passes and giving each section one line of answer makes the page scannable
  - **Measurement**: build `web/harness/weekly.html` (a synthetic report of real size: 32 checks, 30 passed)
    for this branch and for `fix/weekly-menu`, open both at 1440 px in a headless browser, and read
    `document.documentElement.scrollHeight`, the height above the MoneyWiz block, and the words in
    `main` before any click
  - **Success**: page height at least 50 % lower than `fix/weekly-menu`; every open item visible without a
    click; axe reports 0 violations
  - **Pivot**: if the height falls under 25 %, change the order of sections, not the spacing
  - **Anchor**: Nielsen Norman Group, progressive disclosure

- [ ] A scored set of made-up rows measures how often the categorizer is right
  - **ID**: categorize-scored-test-set
  - **Tags**: evals, moneywiz, categories
  - **Details**: `evals/categorize/rows.csv` holds made-up rows in three parts: history (teaches),
    dev (may guide changes) and heldout (score printed, never tuned on). An agent wrote the rows and
    no person has checked them yet. `engine/tests/categorize_eval.rs` scores `picks_with` on them.
  - **Blocked**: owner step, after the set is merged. 1. Check or rewrite the hard rows and decide
    what counts as wrong. 2. Run `bin/cashcast moneywiz categorize --check` and note only the two
    percentages.
  - **Hypothesis**: a scored set shows where the rules fail. Prediction, written before the first
    run: the rules alone give the right answer on 55 % to 75 % of the heldout rows.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test categorize_eval -- --nocapture`
  - **Success**: every scored row reaches the categorizer, and the run prints right, wrong and no
    answer for dev and for heldout.
  - **Pivot**: if the rules score 85 % or more on heldout, the set is too easy: add harder rows
    before any model work.
  - **Anchor**: Kapoor and Narayanan 2023, leakage in machine-learning evaluation (keep a held-out part).
  - **Observed**: 2026-12-22, first run: heldout 28 of 44 right (63 %), dev 42 of 64 (65 %).

- [ ] Judge evals grade the skill's real output, not a hand-written answer
  - **ID**: evals-live-skill-output
  - **Tags**: evals, judge, purchase
  - **Details**: Found 2026-11-29 by the llm-evaluation judge on the purchase cases (4/10).
    `evals/run.sh` sends each case's hand-written `response` to the judge, so a broken
    `SKILL.md` still passes. Add a `--live` mode that runs the skill on each `input`, saves the
    output, and judges that file; keep `bad_response` as the control. Also add purchase cases
    for "ask once whether they ordered" and "no Gore-Tex" held on a second search.
  - **Hypothesis**: a deliberate break in `skills/purchase/SKILL.md` (rule 1 deleted) turns at
    least 1 of 3 purchase cases red in live mode, against 0 of 3 today.
  - **Measurement**: delete rule 1 in a scratch copy, then `evals/run.sh purchase --live`.
  - **Success**: 1 or more of 3 cases FAIL with the break and 3 of 3 PASS without it.
  - **Pivot**: if live runs cost over 5 minutes per case, run live mode weekly only.
  - **Anchor**: Zheng et al. 2023, Judging LLM-as-a-Judge (MT-Bench).

- [ ] `moneywiz edit --fixes` settles the card payments the bank proves
  - **ID**: auto-settle-card-payments
  - **Tags**: moneywiz, engine, tests, auto-settle
  - **Details**: Found 2026-12-22. A one-sided transfer leg and the one plain deposit that is its other
    half were only proposed ("Join proposal"), and a category on the deposit (the import's own, or a
    generic Return) held the row. Rule 1 (`engine/src/moneywiz_auto_settle.rs`) joins them when the
    leg link is empty or gone, each row is the other's only candidate within 3 days, both equal their
    own bank row, and neither account is a gift or untracked account. A category blocks only when the
    owner chose it. Rules 2 (two plain halves) and 3 (wrong partner) follow in a second PR.
  - **Files**: `engine/src/moneywiz_auto_settle.rs`, `engine/src/main.rs`
  - **Acceptance**: a proven card payment is joined; two candidates, no bank row, a hand-set category,
    a gift account or another payee hold the row with a named reason; a second run changes nothing
  - **Hypothesis**: auto-joining proven card payments cuts the owner's open join questions by the rows
    held only by a generic category
  - **Measurement**: `bin/cashcast moneywiz edit --fixes --dry-run` prints `Auto-settle, card
    payments: N joined` and one count per hold reason; compare N with the `join drops category`
    count before the change
  - **Success**: every row held only by a generic or cashcast-set category is joined (0 left under
    `join drops category Return`); 0 joins with a category the owner chose
  - **Pivot**: if one join is later found wrong on the bank site, hold all category joins and ask
  - **Anchor**: docs/agent-reference.md Gotchas 2026-12-22 (half-recorded transfers); decision 0007

- [ ] `moneywiz edit --fixes` relinks a transfer leg to the right partner when the bank proves it
  - **ID**: auto-settle-relink
  - **Tags**: moneywiz, engine, tests, auto-settle
  - **Details**: Rule 3 after `auto-settle-card-payments` and `auto-settle-own-moves`. A transfer leg is
    linked to the wrong account while the true other half is one plain, bank-backed row in a third
    account. Relink only with one candidate. Needs a writer op that changes a leg's link and
    accounts; none exists today. Same hold-reason counts in the preview.
  - **Files**: `engine/src/moneywiz_auto_settle.rs`, `engine/moneywiz-writer/MoneyWizWriter.swift`
  - **Acceptance**: a test where it acts, one per hold case, and a second run changes nothing
  - **Hypothesis**: relinking the proven wrong partners lowers the `Relink proposal` rows to the unproven ones
  - **Measurement**: `bin/cashcast moneywiz edit --fixes --dry-run` counts under "Auto-settle"
  - **Success**: every proposal with one bank-backed candidate settles; 0 with two
  - **Pivot**: if the writer cannot relink safely, keep it a proposal and name the row for the owner
  - **Anchor**: PR for `auto-settle-own-moves`; decision 0007

- [ ] Prove one live two-currency transfer
  - **ID**: auto-settle-cross-currency
  - **Tags**: moneywiz, engine, writer, auto-settle
  - **Details**: The rule, the writer and the read-back check are built (PRs 161 and 167). No live write ran yet: on 2026-12-23 every real
    candidate had a named reason and 0 were ready. Next: the owner's first click on a two-currency pair, then check both amounts.
    Also make the shop case in `each_reason_is_named_for_the_pair_the_check_lists` accept one answer, not two
  - **Files**: `engine/src/moneywiz_auto_fx_pairs.rs`, `engine/src/moneywiz_fx_verify.rs`
  - **Acceptance**: a `--copy-only` run, then one live pair, verify both legs
  - **Hypothesis**: a pair the bank proves can use the layout MoneyWiz itself writes
  - **Measurement**: `bin/cashcast moneywiz edit --fixes --dry-run`, then `--copy-only`
  - **Success**: both legs keep their own amount, currency and rate; 0 other rows change
  - **Pivot**: if the read-back differs on the copy, hold the pair and write nothing live
  - **Anchor**: decision 0007; owner rule 2026-12-22 (never convert or change an amount)

- [ ] Fee pairs reach the page as a one-click suggestion with the fee
  - **ID**: auto-settle-fee-pairs-on-page
  - **Tags**: moneywiz, engine, ui, tests, auto-settle
  - **Details**: `moneywiz_auto_pairs::pairs` finds a transfer that lost a small fee (the outgoing row is
    larger by at most `FEE_CENTS`) and holds it with `Suggestion.fee_cents`. The page candidates
    (`own_moves` in `moneywiz_history.rs`) pair only equal amounts, so a fee pair never gets a row and
    `strong_suggestion` skips it. Make `own_moves` offer a fee-sized pair, and make the page text name
    the fee and the choice (a transfer plus a fee expense). The writer cannot add the fee row yet, so
    the pick needs a plan with a transfer and one new expense row, or stays a note. Counts only in
    the preview.
  - **Files**: `engine/src/moneywiz_history.rs`, `engine/src/moneywiz_auto_pairs.rs`, `engine/src/moneywiz_edit.rs`
  - **Acceptance**: a page test where a fee pair gets `suggested = "transfer"` and a `why` naming the fee; a pair with a larger gap or a second candidate gets none
  - **Hypothesis**: fee pairs on the page lower the owner's unexplained rows
  - **Measurement**: `bin/cashcast moneywiz edit --fixes --dry-run`, count "held, transfer with a fee" (3 on 2026-12-22), and `moneywiz history --check`
  - **Success**: every held fee pair has a page row with its fee; 0 for a gap above `FEE_CENTS`
  - **Pivot**: if the fee row cannot be written safely, show the pair as a note with the fee and never as a click
  - **Anchor**: PR 142; `docs/agent-reference.md` Gotchas 2026-12-22 (fee pairs)

- [ ] List the rows the automatic rules settled, with a reason and Undo
  - **ID**: fix-settled-rows
  - **Tags**: web, engine, moneywiz, ux
  - **Details**: The Fix categories page names the groups the rules explain, with counts and reasons, but
    not the rows. The rows JSON gets a `settled_by_rules` array (day, account, payee, amount, plain reason,
    and the rule's name as a label) and each rule gets a way to take its change back: a joined transfer is
    split again, a remembered row is forgotten. The page shows the list under "Settled by the rules" with
    an Undo that asks first.
  - **Files**: `engine/src/web_fix.rs`, `engine/src/moneywiz_auto_settle.rs`, `web/src/views/FixCategories.tsx`, `docs/user-stories.md`
  - **Acceptance**: a synthetic row settled by each rule is listed with its reason; Undo brings the row
    back to "needs a decision"; no id or config key shows on the page; a canary never reaches the `--check` text
  - **Hypothesis**: when the owner can see and undo what the rules did, they trust the rules and stop
    re-checking MoneyWiz by hand
  - **Measurement**: engine tests `settled_by_rules` and web tests `Settled by the rules`; the owner's next
    review: rows opened in MoneyWiz to check a rule
  - **Success**: every auto-settled row of a synthetic month is listed with a reason; Undo restores 100 % of
    them in one click each
  - **Pivot**: if a rule's change cannot be taken back safely, list its rows without Undo and say which rule did it
  - **Anchor**: owner feedback 2026-12-22; Nielsen 1994, "user control and freedom"

- [ ] Writer ops for the three statistics-pair decisions the bank proves: relink, cash leg, unlink
  - **ID**: statistics-pair-writer-ops
  - **Tags**: moneywiz, engine, writer, auto-settle
  - **Details**: Owner 2026-12-22: the statistics check should decide what the bank proves. Three of the four
    rules need a writer op that does not exist, and the writer cannot run in a cloud session or a worktree
    without the owner's app. (a) **Relink**: a transfer leg equal to its own bank row, linked to an unrelated
    leg, whose true partner exists once in both banks: point both legs at each other (needs a `relink` op that
    sets `senderTransaction`/`recipientTransaction` on two legs). (b) **Cash leg**: a wallet leg with no
    export whose bank leg is equal to its bank row: set the wallet leg's amount and day to the bank leg's
    (the bank wins; needs `set_amount`/`set_date` on a transfer leg, today refused for non-plain rows).
    (c) Joining a half that sits as a plain row in another own account already ships (`moneywiz edit --fixes`, PR 142).
    (d) **Unlink**: two linked legs, each equal to its own bank row, with no true partner for one: clear the
    links so each leg is a plain row with its own story in Fix categories (needs an `unlink_pair` op). Each
    rule: a dry-run line with counts, a copy-only run that proves no balance changes, the backup and verify
    path, and two possible partners means no decision. Reuse `moneywiz_auto_pairs`; write no second matcher.
  - **Files**: `engine/moneywiz-writer/MoneyWizWriter.swift`, `engine/src/moneywiz_edit.rs`, `engine/src/moneywiz_auto_pairs.rs`
  - **Acceptance**: one fake-join test per rule where it acts and one per hold case; `edit --copy-only` on the owner's data verifies every balance unchanged; a second run changes nothing
  - **Hypothesis**: settling the proven pairs leaves the statistics check only the pairs the bank cannot prove
  - **Measurement**: `bin/cashcast weekly --status`, check `data-check-items` value, before and after one `moneywiz edit --fixes`
  - **Success**: the 5 pairs of 2026-12-22 drop to the ones with two possible partners; 0 balances change in the verify report
  - **Pivot**: if a writer op cannot be proven on a copy, keep that rule a dry-run proposal and list the pair with its reason
  - **Anchor**: decision 0007 and 0011; owner request 2026-12-22

- [ ] Judge the learning loop by accuracy, not by the planted name
  - **ID**: forecast-learn-accuracy-eval
  - **Tags**: forecast, engine, eval, learning-loop
  - **Details**: The first eval (seed 20261222) missed its line: 20 of 40 planted worlds, 0 of 20 lumpy ones. The goal is the most
    accurate method; the planted name was a proxy. Add `FORECAST_EVAL_SEED` (a comma list) and a new test on fresh seeds. If
    combined methods are not better out of sample, the gate picks noise: fix the gate under this test
  - **Files**: `engine/tests/forecast_eval.rs`, `engine/src/forecast/learn.rs`, `docs/evals/net-worth-forecast.md`
  - **Acceptance**: the eval page shows the result per seed, misses included
  - **Hypothesis**: the gated loop ends within 0.5 WAPE points of the planted method in most planted worlds
  - **Measurement**: `FORECAST_EVAL_SEED=20270105,20270112,20270119 scripts/forecast-eval.sh`
  - **Success**: at least 80 % of 120 planted worlds within 0.5 points; wrong switches in at most 5 % of null worlds; coverage 75 to 85 %; the loop at most 1 point worse than never switch
  - **Pivot**: keep the mode manual; commit a tighter gate first, then test it on three more fresh seeds
  - **Anchor**: FPP3 5.10 and 13.4; decision 0023

- [ ] The learned method changes the shown forecast, not only its score
  - **ID**: forecast-learned-method-shown
  - **Tags**: forecast, engine, learning-loop
  - **Details**: `[forecast] baseline` fills every month up to the owner's number. When it is above the learned method, `method = "auto"` can
    switch and the page shows the same numbers. Let the champion decide: fill to the baseline only when "your own baseline" is
    the champion or the owner named a method. Say on the page which one decides
  - **Files**: `engine/src/forecast/model.rs`, `engine/src/forecast/learn.rs`, `docs/decisions/0023-forecast-learns-with-a-gate.md`
  - **Acceptance**: a synthetic home in auto mode with a high baseline shows the champion's spending; a named method keeps the fill
  - **Hypothesis**: showing the learned method lowers the month-end miss the owner sees
  - **Measurement**: `bin/cashcast backtest --learn`, the policy line, against the shown method's row
  - **Success**: the shown method's month-end miss is at most the "never switch" miss
  - **Pivot**: keep the fill and show the learned number beside it
  - **Anchor**: decision 0023; PR 178

- [ ] Every surface shows names, never ids
  - **ID**: labels-remaining-surfaces
  - **Tags**: web, engine, ux
  - **Details**: Forecast "Change:" lines, net worth rows, reminders, the invest plan, the strategy and the weekly status call `Labels::load`
  - **Files**: `engine/src/labels.rs`, `tests/parity/labels-guard.sh`
  - **Acceptance**: the guard covers each surface
  - **Hypothesis**: one label function on every surface ends id leaks
  - **Measurement**: `tests/parity/labels-guard.sh` and a real-user run
  - **Success**: 0 ids shown
  - **Pivot**: a surface that needs ids gets a separate `...Id` field
  - **Anchor**: owner rule 2026-12-22 (labels, never ids)

- [ ] Download the activity file of the account held for someone else
  - **ID**: wealthsimple-held-account-file
  - **Tags**: fetchers, wealthsimple, statistics
  - **Details**: The pass-through rule has no bank evidence: `weekly --status` says "No file for the account you hold for someone else". Save that
    account's activity file in the attended run. Read only; never move its money
  - **Files**: `fetchers/src/sites/wealthsimple.ts`
  - **Acceptance**: a synthetic held account gives one file in the inbox
  - **Hypothesis**: with the file, the rule explains the held-money pairs
  - **Measurement**: `bin/cashcast weekly --status`, the statistics items before and after
  - **Success**: the status line is gone and at least 1 item closes
  - **Pivot**: if the site has no activity export for it, use its monthly statement
  - **Anchor**: PR 177; owner answer 2026-12-22 (count it as neither)

- [ ] A late E*TRADE Download button is not "nothing to download"
  - **ID**: etrade-late-button
  - **Tags**: fetchers, etrade
  - **Details**: A tax year whose button turns on late counts as empty. Wait up to half the step time before saying so. In the live run, note
    which years say "its button is off"
  - **Files**: `fetchers/src/sites/etrade.ts`
  - **Acceptance**: a fixture button that turns on after 1.5 s still gives its file
  - **Hypothesis**: a short wait separates a slow button from an empty year
  - **Measurement**: the fetchers test for the late button; the live run's named years
  - **Success**: 0 years called empty that have a file on the site
  - **Pivot**: if the button never changes state, read the page's own empty text instead
  - **Anchor**: PR 172

- [ ] Let the owner act from the Fix categories page
  - **ID**: fix-page-actions
  - **Tags**: web, engine, moneywiz, ux
  - **Details**: Follow-up to `fix-row-story`. First the Link action on a pair card (the payload names the
    one plain row a left-over row can join), then review one by one, accept all with a preview, picker
    order by kind, named and forgettable "Leave" decisions, one confirm dialog, picks that survive a
    reload, a "Settled for you" list with Undo, and the "Remove from totals" wording for accounts.
    Done so far: the pair-card link and picker order (PR 144); review one by one, accept all with a preview
    and picks kept across a reload (PR 154); "Your decisions" with Forget, "Settled by the rules" lines, one
    shared confirm dialog and "Remove from totals" (PR 160). Left: the row-level "Settled for you" list
    (task `fix-settled-rows`).
  - **Files**: `engine/src/open_transfers.rs`, `engine/src/moneywiz.rs`, `web/src/views/FixCategories.tsx`, `docs/user-stories.md`
  - **Acceptance**: a pair card with one candidate links in one click and applies through the same preview;
    several candidates offer no link; a refusal shows at the card line
  - **Hypothesis**: with the link on the card, the 6 open transfer pairs close without opening MoneyWiz
  - **Measurement**: web tests `Link on a pair card`; engine tests `join` in `moneywiz`; the owner's next
    review: open pairs on the page
  - **Success**: every pair with exactly one candidate links in one click; 0 links offered for 0 or 2+ candidates
  - **Pivot**: if the writer refuses more than 1 of 6 offered links, offer links only for proven pairs
  - **Anchor**: owner feedback 2026-12-22; page review `fix-page-review.md` (12 findings)

- [ ] Show the story of each row in Fix categories
  - **ID**: fix-row-story
  - **Tags**: web, engine, moneywiz, ux
  - **Details**: The owner opened Fix categories and could not decide: "it doesn't provide enough info".
    Each row gets a story in the private rows JSON: what happened in one sentence, up to 3 possible
    other sides (opposite sign, same amount, within 4 days, linked or not), up to 3 earlier rows with
    the same payee and the count per category, what each pick does to the totals, a suggestion with its
    reason (a move into a `[moneywiz.gift_accounts]` account suggests that category), the usual month
    and the biggest rows for the two outlier groups, and the purchase a refund may undo. Short facts
    stay visible; longer lists sit behind "Show more". The `--check` text stays counts only. Two fixes
    on the page: "MoneyWiz stays as it is" must say what the pick really does (it only records the
    row in `[moneywiz.accepted_rows]`; the row still counts as earned or spent), and the header shows
    one clear pair of numbers (rows flagged in MoneyWiz, rows listed on this page).
  - **Files**: `engine/src/moneywiz_history.rs`, `web/src/views/FixCategories.tsx`, `docs/user-stories.md`
  - **Acceptance**: a synthetic row shows each fact; a leak test finds no canary in `--check` text;
    keyboard shortcuts still work
  - **Hypothesis**: with the story on the row, the owner decides a row without opening MoneyWiz or a
    bank, so fewer rows end as "Leave as is" by default
  - **Measurement**: `scripts/check.sh changed` engine tests `fix_row_story` and web tests
    `FixCategories` story; the owner's next review: count of rows that end as "leave as is"
  - **Success**: every flagged row in a synthetic set carries a story sentence; at most 3 items per
    list; 0 canaries in `--check` output; owner settles 340 rows in one sitting
  - **Pivot**: if the rows JSON grows more than 3x, load the story per row on demand
  - **Anchor**: owner feedback 2026-12-22; Nielsen 1994, "visibility of system status" (show the
    reason next to the choice)

- [ ] Auto-settle outlier rows and old accounts outside net worth in `moneywiz history --check`
  - **ID**: auto-settle-outliers-and-off-net-worth
  - **Tags**: moneywiz, engine, history, fix-categories
  - **Details**: Lane C of the fix-automation fleet (2026-12-22). Two groups ask about things that
    often need no decision. (1) A large, bank-backed outlier row whose payee usually has that
    category (or is a yearly bill) moves to "explained" with its reason. The rest is held with a
    plain reason (new payee, no bank row, possible duplicate, possible own move). (2) An account
    outside net worth that `[moneywiz.out_of_scope]` declares "not in use" or "closed", or that has
    no row in the last 180 days, keeps counting its past rows and needs no question. Also define
    "stop asking" (`accepted_accounts`) and "remove from totals" (`not_tracked`).
  - **Files**: `engine/src/moneywiz_outliers.rs`, `engine/src/moneywiz_history.rs`,
    `engine/tests/moneywiz_outliers.rs`, `docs/`
  - **Acceptance**: one test where each rule acts, one per hold reason, one that a second run changes
    nothing, one that a row the owner decided is never touched
  - **Hypothesis**: payee history plus the declared account note settle most of the 64 outlier rows
    and the 271 off-net-worth rows without a question
  - **Measurement**: `bin/cashcast moneywiz history --check` counts per group and per reason
    (owner runs it on real data); `cargo test -p cashcast-engine --test moneywiz_outliers`
  - **Success**: outlier-month + outlier-row asks drop by at least 50 %; off-net-worth asks drop to
    only accounts with rows in the last 180 days and no note; 0 held rows without a reason
  - **Pivot**: if fewer than 20 % settle, drop the yearly-bill rule and raise the payee history to
    2 earlier rows; if any settled row was a real duplicate, require a bank row on the same day
  - **Anchor**: Kohavi, Tang, Xu 2020 (trustworthy experiments); the real-data counts of 2026-12-22

- [ ] Fix categories picks survive a page reload
  - **ID**: fix-view-picks-survive-reload
  - **Tags**: web, fix-categories, tests
  - **Details**: Found 2026-12-21 by the goal judges. The picks in the Fix categories view live in
    component memory, so a reload loses the batch. Keep the batch in browser-page
    `sessionStorage` (page-tab scope, cleared when the tab closes). Encode each name before
    storing it: category paths hold "/" and names can hold "," or ":".
  - **Files**: `web/src/views/FixCategories.tsx`, `web/src/test/fixcategories.test.tsx`
  - **Acceptance**: a pick survives a remount; a name with "," ":" and "/" round-trips intact
  - **Hypothesis**: storing the encoded batch means a reload loses 0 picks instead of all of them
  - **Measurement**: `cd web && pnpm test fixcategories`; the new test picks a row with category
    "A,B:C/D", remounts, and checks the batch still lists it
  - **Success**: the new test passes and fails when the storage call is removed
  - **Pivot**: if `sessionStorage` is blocked in the web app's shell, keep the batch in a server
    side draft instead
  - **Anchor**: Nielsen 1994, heuristic 5 (error prevention); judge findings 2026-12-21

- [ ] Read the Fix categories, Weekly, Strategy and Forecast views on real data in a browser
  - **ID**: views-real-data-proof
  - **Tags**: web, owner, proof
  - **Details**: Found 2026-12-21 by the goal judges. Nobody has read these four views on real
    data in a browser, at 375 px and at desktop width. Owner opens `bin/cashcast web`; an attended
    agent session reads each view and notes only structure and counts, never values.
  - **Files**: `web/src/views/`, `tests/e2e/us-41-fix-categories.sh`, `tests/e2e/us-42-local-reports.sh`
  - **Acceptance**: each view read at both widths; no horizontal page scroll at 375 px; the owner
    confirms each view
  - **Hypothesis**: real data shows layout or wording faults the synthetic fixture does not
  - **Measurement**: `scripts/e2e.sh us41` and `scripts/e2e.sh us42` at a 375 px viewport pass with
    no horizontal page scroll; count of views the owner confirms (target 4 of 4)
  - **Success**: both scripts pass at 375 px and the owner confirms 4 of 4
  - **Pivot**: if a view fails at 375 px, fix that view first and file the rest as separate tasks
  - **Anchor**: WCAG 2.2 SC 1.4.10 (reflow); judge findings 2026-12-21

- [ ] Decide whether the web app gets a translation layer (en-CA and ru)
  - **ID**: web-labels-i18n-decision
  - **Tags**: web, i18n, owner-decision
  - **Details**: Found 2026-12-21. The web app has no translation layer and is English-only
    today. A judge asks for en-CA and ru. The owner decides first: yes (which views first) or no
    (record it in a decision note and close the task).
  - **Files**: `web/src/` (labels), `docs/decisions/`
  - **Acceptance**: the owner's answer is recorded; on yes, every label key exists in both catalogues
  - **Hypothesis**: one catalogue per language removes hard-coded labels, so adding a language
    needs no view change
  - **Measurement**: if yes, `cd web && pnpm test i18n`: a test that every label key exists in
    both catalogues
  - **Success**: 0 keys missing in either catalogue
  - **Pivot**: if the owner says no, write decision 0020 (English only) and delete this block
  - **Anchor**: W3C i18n best practices (externalize strings); judge findings 2026-12-21

- [ ] The transfer plan drops a bank whose site balance disagrees with an independent source
  - **ID**: transfers-refuse-mismatched-balance
  - **Tags**: transfers, safety, engine
  - **Details**: Found 2026-12-21. `plan()` in `engine/src/transfers.rs` takes the balance map as
    given. The cross-check against MoneyWiz or an export is only a skill step (2c). Add a check:
    a site balance that differs from the independent source beyond a tolerance leaves that bank
    out of the plan with a named reason (the bank id and "balance disagrees", no amount).
  - **Files**: `engine/src/transfers.rs`, `engine/tests/transfers.rs`, `skills/bank-balances/SKILL.md`
  - **Acceptance**: a mismatched balance drops the bank and names the reason; a matching one plans it
  - **Hypothesis**: a code check catches a wrong site balance before a transfer is planned, which
    a skill step cannot guarantee
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test transfers mismatched_site_balance_refuses_bank`
    and `... --test transfers matching_site_balance_plans_the_bank`
  - **Success**: both tests pass; the first fails when the check is removed
  - **Pivot**: if more than 1 false drop in 4 weeklies, widen the tolerance or warn instead of drop
  - **Anchor**: Saltzer and Schroeder 1975 (fail-safe defaults); skill step 2c

- [ ] A leak test covers the Fix categories view and `moneywiz history --check` outputs
  - **ID**: fix-view-json-canary-test
  - **Tags**: privacy, tests, web
  - **Details**: Found 2026-12-21. No leak test covers the fix-view JSON and the
    `moneywiz history --check` output. Add canary amounts, payees and digits to a synthetic
    fixture and assert none reaches the plain CLI output.
  - **Files**: `engine/tests/web_fix.rs`, `engine/tests/moneywiz_history.rs`
  - **Acceptance**: the canaries are absent from the plain output; the output holds counts only
  - **Hypothesis**: a canary test turns a silent leak into a failing test
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test web_fix canary` and
    `... --test moneywiz_history canary`
  - **Success**: both pass, and fail when a canary is printed on purpose
  - **Pivot**: if the web JSON must hold names for the owner's own page, scope the test to the
    plain CLI output and gate the JSON by consent
  - **Anchor**: AGENTS.md rules 5 and 8 (canary strings in tests); judge findings 2026-12-21

- [ ] Record where the vault key, the telemetry key and `private/` live
  - **ID**: privacy-keychain-and-private-location
  - **Tags**: privacy, docs, owner-decision
  - **Details**: Found 2026-12-21. Write in `docs/privacy.md` the decision that the paperwork
    vault key and the telemetry key live in the macOS Keychain, and that `private/` sits inside
    the checkout (gitignored, kept out by the allowlist). The owner confirms or changes it.
  - **Files**: `docs/privacy.md`
  - **Acceptance**: a decision line names both facts and the owner's answer
  - **Hypothesis**: one stated decision stops judges and agents re-asking where keys and data live
  - **Measurement**: `rg -n "Keychain" docs/privacy.md` shows the decision line
  - **Success**: the line is present and the owner has confirmed it
  - **Pivot**: if the owner moves `private/` outside the checkout, file a task for the path change
  - **Anchor**: OWASP ASVS 2.10 (secrets storage); judge findings 2026-12-21

- [ ] Views read a positive card balance as owed and flag a wallet with no rate
  - **ID**: networth-card-sign-and-no-rate-tests
  - **Tags**: net-total, tests, cards
  - **Details**: Found 2026-12-21. Add tests that a positive card balance reads as owed in the
    views and that a foreign wallet with no rate is flagged, not zeroed. Related, not equal:
    `card-sign-auto-check` adds a warning in the sync and `net-total-other-edge-tests` covers the
    strategy section only.
  - **Files**: `engine/tests/net_total.rs`, `web/src/test/views.test.tsx`
  - **Acceptance**: two named tests pass: a positive card balance shows as owed; a no-rate wallet
    is listed as not counted and is not shown as 0
  - **Hypothesis**: both edges already behave right and the tests lock them in
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test net_total positive_card_balance_reads_as_owed`
    and `... --test net_total wallet_with_no_rate_is_flagged_not_zeroed`
  - **Success**: both pass and fail when their branch is removed
  - **Pivot**: if an edge fails, fix it first with the test as the failing reproduction
  - **Anchor**: Myers, *The Art of Software Testing* (boundary values); judge findings 2026-12-21

- [ ] Re-apply the fetcher behaviours left out of the weekly views PR after PR 94
  - **ID**: fetchers-reapply-after-pr94
  - **Tags**: fetchers, attended, weekly
  - **Details**: PR 94 took a different version of the attended-download work, so this
    branch's version stayed out of the weekly views PR. It lives on the local branch
    `keep/1220-full` at bd23cc5a (never pushed). Left out, by file:
    `fetchers/src/real-chrome.ts` (plain-Chrome attended batch: one window, a tab per
    provider, a kept profile with the password manager, script disconnected during sign-in),
    `fetchers/src/popup-reader.ts` (unknown pop-up text goes only to a local model; its
    advice is checked before any click), `fetchers/src/sites/sunlife.ts` (close unnamed
    survey and news dialogs; read the plan total only next to a known label),
    `connectors/scripts/sunlife-history.js` (history script fix),
    `fetchers/test/{real-chrome,popup-reader,sunlife-history}.test.ts` and the
    `CASHCAST_POPUP_MODEL=off` line of `fetchers/test/helpers.ts`; the TD and Wealthsimple
    dashboard recognition, grouped-download handling in `engine/src/fetch_run.rs`, and the
    `fetch run` parts of `fetchers/src/cli.ts` and `site.ts` where main's version won; the docs
    that describe them (`docs/privacy.md` pop-up and extension rows, the US-40 attended batch
    line, `connectors/playbooks/sunlife.md`, the one-window rule in SKILL.md and README, two
    AGENTS.md gotcha rows). Two sign-in URL patterns in that code are guesses.
  - **Files**: the files above, on `keep/1220-full`
  - **Acceptance**: each behaviour is re-applied on top of main as its own small PR with its
    test, or dropped on purpose with a note here
  - **Hypothesis**: re-applying them one by one on main's batch code keeps every test green
    and removes the CAPTCHA loop in attended batches
  - **Measurement**: `cd fetchers && pnpm test` and `scripts/e2e.sh us40`; count of listed
    behaviours still open
  - **Success**: open behaviours 7 -> 0 with both commands green
  - **Pivot**: if two behaviours need more than 30 lines of change in main's batch code,
    stop and write a decision note on which design wins
  - **Anchor**: decision 0018 (scripted downloads); PR 94

- [ ] Scotiabank: prove the last account and read balances on the new layout
  - **ID**: scotiabank-live-gaps
  - **Tags**: fetchers, scotiabank, attended
  - **Details**: One attended run ended `ok` on 2026-12-21 (3 files, 4 balances, 338 s). Account 5
    (an investment account) has no export and is skipped. Earlier runs met the browser's network
    error page; the cause is not proven (never work around a refusal). CIBC's grouped layout reads
    no balances. The downloads are now read over CDP in the tab (decision 0022 item 8), so every
    bank needs a new live proof.
  - **Files**: `fetchers/src/sites/scotiabank.ts`, `fetchers/src/sites/cibc.ts`, `fetchers/test/gaps.test.ts`
  - **Hypothesis**: fewer page loads keep the bank reachable, and the list rows hold the balances
  - **Measurement**: attended runs, the `status`, `step`, `files` and `balances` of the fetch status line
  - **Success**: 2 runs in a row end `ok` with a file per account with activity and balances above 0
  - **Pivot**: the bank refuses 2 runs: stop scripting Scotiabank and export by hand
  - **Anchor**: decision 0022; AGENTS.md rule 6

- [ ] Fetch report: name every account a run skipped, not only one cause
  - **ID**: fetch-report-all-gaps
  - **Tags**: fetchers, report
  - **Details**: Review of PR 111 (2026-12-22), no must-fix. A money-word skip is not said when a
    later step stops the bank; `money-word` also hides an earlier `drift` or TD card gap; and its
    advice says "that account" even when the refused control stopped the whole bank.
  - **Files**: `fetchers/src/site.ts`, `engine/src/fetch_run.rs`, `fetchers/test/money-guard.test.ts`
  - **Hypothesis**: naming each gap means the owner exports every missing account by hand
  - **Measurement**: a test with one drift gap, one money-word gap and a later stop
  - **Success**: all three causes are in the report
  - **Pivot**: the status line cannot carry more than one cause without account text: keep one
  - **Anchor**: decision 0022; AGENTS.md rule 8

- [ ] TD card: prove the page behind the card's Download button
  - **ID**: td-card-activity-servlet
  - **Tags**: fetchers, td, attended
  - **Details**: The owner allowed the script to open the page behind the card page's one Download
    button (`OCATransferInServlet`). It opens once per run, only from that click (decision 0022
    item 5). Nobody has seen what comes after. The script accepts a file or the known period and
    format dialog; anything else is a named gap with a masked outline. The live proof is open: after
    the first attended run, read `fetch shape td` when the card is still a gap and build from it.
  - **Files**: `fetchers/src/site.ts`, `fetchers/src/sites/td.ts`, `fetchers/test/sites/td/cases.ts`
  - **Hypothesis**: the address is a read-only hand-over that holds the card's download
  - **Measurement**: attended TD runs, `files` in the status line and the card gap in the report
  - **Success**: 2 runs in a row save one file per account with activity, card included
  - **Pivot**: the page can move money: keep the card a hand export for good
  - **Anchor**: AGENTS.md rule 6 (money actions are never done)

- [ ] Close the open items of the review-1220b follow-up
  - **ID**: review-1220b-followups
  - **Tags**: review, moneywiz, weekly
  - **Details**: The re-review found 0 new must-fix. Details: the Fix round section of the
    local review file review-1220b.md. Open items:
    - weekly status, downloads: a bad `fetch.scripts` value drops services from the table again (finding 2, partly closed)
    - weekly baseline: `take_baseline` collects before it checks the stored one
    - payroll clearing guard allows a tracked bank account (finding 11, partly closed); the payee link is not copied
    - calendar check has no freshness test (finding 13, partly closed)
    - writer: the delete guard for split rows is still open; the Swift guards have no automated test
    - cache clear after an action has no test
    - review notes 14 to 18, 20, 21 and the 5 new notes
  - **Files**: `engine/src/web_reports/`, `engine/src/moneywiz_edit.rs`, `engine/moneywiz-writer/MoneyWizWriter.swift`
  - **Acceptance**: a re-review of those paths reports 0 open should-fix
  - **Hypothesis**: each item closes with one small test or guard, so the re-review ends clean
  - **Measurement**: a re-review of those paths; count of open should-fix items
  - **Success**: open should-fix items from 7 groups -> 0
  - **Pivot**: if an item needs a redesign, move it to its own task with an owner question
  - **Anchor**: review-1220b.md (local review file)

- [ ] Pension member rows with no employer row on their day wait for a re-download
  - **ID**: pension-member-rows-as-transfers
  - **Tags**: moneywiz, pension, transfers, owner-decision
  - **Details**: Applied 2026-12-20: 90 member rows became transfers from the archived,
    out-of-net-worth "Payroll clearing" account (`[moneywiz.payroll_clearing]`,
    `moneywiz edit --payroll`), each on a day that also holds an employer row, so the label
    is trusted. The pension balance, `diagnose` ("Last day off: none") and the sync dry run
    (0 to add) are unchanged. 90 more rows read "member" on a day with no employer row: an
    old download labels every payroll row "Member", so they stay income for now. Step: re-download
    those dates from Sun Life (`connectors/playbooks/sunlife.md`), keep both files, then run
    `bin/cashcast moneywiz edit --payroll --dry-run`. The line "Payroll rows: N to transfers,
    N unsure, N employer" reports the unsure count; apply with `moneywiz edit --payroll`.
  - **Files**: `engine/src/moneywiz_edit.rs` (`payroll_edits`), `connectors/playbooks/sunlife.md`,
    `connectors/playbooks/moneywiz.md`
  - **Acceptance**: the dry run reads "0 unsure", the pension account's member rows are all
    transfers, the employer rows stay income, and `moneywiz sync --dry-run` shows 0 to add
  - **Hypothesis**: a fresh download of the 90 dates labels each row correctly, so the planner
    can move them without a payslip check
  - **Measurement**: the "Payroll rows" line of `bin/cashcast moneywiz edit --payroll --dry-run`
    (unsure 90 on 2026-12-20)
  - **Success**: unsure 90 -> 0 and employer rows stay 96
  - **Pivot**: if a new download still labels a whole day "Member", check that day against a
    payslip and leave it as income by name in `profile.toml`
  - **Anchor**: decision 0014 (net total north star); owner rule 2026-12-20 (member
    deduction is a transfer of the owner's own money)

- [ ] Refunds under the income category Return move to the expense category of their purchase
  - **ID**: refunds-need-a-choice
  - **Tags**: moneywiz, categories, refunds, owner-decision
  - **Details**: Found 2026-12-20. Owner rule: a refund stays in the expense category of its
    purchase and lowers that spending. `[[refund_match]]` moved the 15 clear matches
    (applied 2026-12-20, verified 15 of 15). 92 rows remain: 35 whose fitting purchases sit
    in several categories, and 57 with no purchase in the 120-day window. A longer window
    made it worse (more "several"). The owner picks a category for each, in chunks by
    month, or says a row is not a refund (cash back, a rebate) so it stays income.
    Then add the choices as `[[row]]` category edits and apply.
  - **Files**: `engine/src/moneywiz_edit.rs` (`[[refund_match]]`), `connectors/playbooks/moneywiz.md`
  - **Acceptance**: no plain row is left in the income category Return except true income
  - **Hypothesis**: filing each refund under its purchase makes the spending report show
    the real net spending per category
  - **Measurement**: the first line of `refund match` in
    `bin/cashcast moneywiz edit --dry-run` with a `[[refund_match]]` rule (rows in Return);
    on 2026-12-20: 92
  - **Success**: rows in Return 92 -> 0
  - **Pivot**: if over half of the 92 are not refunds, make a new income category for them
    and retire the Return one
  - **Anchor**: owner rule 2026-12-20 (a refund lowers the spending it undoes)

- [ ] Download scripts read only the bank logins from 1Password
  - **ID**: fetch-scoped-1password
  - **Tags**: fetch, security, 1password
  - **Details**: Found 2026-12-07 at the first real-run setup. The 1Password desktop
    integration asks to give the whole terminal session full access to the owner's family
    account; the owner refused ("I will not give you full access. It must be specific").
    The code side is done (2026-12-07): `fetch run` passes `CASHCAST_FETCH_OP_TOKEN` from
    `private/.env` to the script only, strips every other `OP_` variable, and `op` never
    falls back to the desktop app (decision 0018). Left for the owner: in 1Password make a
    vault (for example `cashcast-banks`) with only the 8 bank logins, then a service account
    with read-only access to that vault (Developer → Service accounts; the token shows
    once), and add `CASHCAST_FETCH_OP_TOKEN=<token>` to `private/.env`. Then an agent adds
    `[fetch.<service>] username`/`password` references into that vault in `cashcast.toml`.
  - **Files**: `private/.env` (owner), `private/cashcast.toml` (`[fetch.<service>]`)
  - **Acceptance**: the next real `fetch run` fills sign-ins from the vault with no
    full-account prompt
  - **Hypothesis**: a vault-scoped token lets the Sunday run sign in to the 8 banks with no
    full-account grant
  - **Measurement**: sign-ins filled from 1Password on the next real run, out of 8 (owner
    counts the prompts it skipped)
  - **Success**: 6 of 8 or more filled, 0 full-account prompts
  - **Pivot**: if the Families plan has no service accounts, keep `--headed` and the owner
    signs in each week
  - **Anchor**: Saltzer and Schroeder 1975 (least privilege)

- [ ] The MoneyWiz writer turns a plain pair with a fee, two currencies or a MoneyWiz-only side into one transfer
  - **ID**: writer-plain-pair-to-transfer
  - **Tags**: moneywiz, writer, transfers
  - **Details**: Found 2026-12-20. Every move between the owner's own accounts is a transfer.
    `moneywiz::find_moves` pairs the plain rows of such a move, but `edit --fixes` can only
    delete the plain rows and let the next sync add one transfer link, and that works only
    for the same amount in one currency with both sides backed by a bank row. A pair with a
    fee between the sides, in two currencies, or with a side no bank file backs would lose
    the fee or a side, so the sync report lists it under "Own moves still plain" as "by
    hand". Add a writer operation (Core Data, never raw SQL, decision 0007) that turns the
    two plain rows into one transfer in place, keeps a fee as its own fee row, and stores
    both amounts for two currencies. Then `edit --fixes` plans it from `Moves::manual`.
    Status 2026-12-20: the writer now turns one plain deposit into a transfer from a named
    account (`to_transfers`, same day, amount and text; used for the pension). The four by-hand
    moves each need the other plain side deleted, and two have a fee and two a second currency
    between the sides, so none is safe with that op alone; the fee and two-amount parts are left.
  - **Files**: `engine/moneywiz-writer/`, `engine/src/moneywiz_edit.rs`,
    `engine/src/moneywiz.rs` (`find_moves`), `engine/tests/moneywiz_edit.rs`
  - **Acceptance**: the "Own moves still plain" line "Convert in MoneyWiz by hand" counts 0
    in a sync dry run, and each balance is unchanged
  - **Hypothesis**: a writer operation that converts the pair in place removes the
    by-hand moves without changing a balance
  - **Measurement**: the "Convert in MoneyWiz by hand" total in the `Own moves still plain`
    table of `bin/cashcast moneywiz sync --dry-run`
  - **Success**: 0 by-hand moves (4 on 2026-12-20), and `moneywiz diagnose` shows no new gap
  - **Pivot**: if MoneyWiz cannot store two amounts or a fee on one transfer, keep the pair
    as two plain rows in one chosen category and report it as accepted
  - **Anchor**: decision 0007 (the writer is the only code that writes MoneyWiz)

- [ ] The stock plan account's negative cash matches its live site
  - **ID**: moneywiz-review-live-balances
  - **Tags**: moneywiz, net-total, owner
  - **Details**: Found 2026-12-06 in the MoneyWiz account-settings review, which listed one
    credit card above zero and one broker account's cash below zero. The card was a real
    credit (proved from its rows 2026-12-22; the PR 79 flip was removed). The broker
    cash is explained but not checked live: the share count equals the broker files, the latest
    vest is booked as a buy paid from cash, and the sale that funds it is not in the downloaded
    files yet (inferred). The private follow-ups report names the account.
  - **Files**: none until the cause is known; `engine/src/pdf/etrade.rs` if a row error
  - **Acceptance**: after the next statement import, the account's cash in
    `bin/cashcast moneywiz status` is compared with the live site on the same day and recorded
    in the private report; a mismatch gets its cause from `moneywiz diagnose` and a fix task
    with a failing test
  - **Hypothesis**: the next statement holds the sale, and the cash returns to the live value
    with no code change
  - **Measurement**: live site cash against `bin/cashcast moneywiz status` for the account,
    same day, after the next statement import
  - **Success**: within 1.00 of the live site, in account currency
  - **Pivot**: if the statement holds the sale and the cash is still below zero, it is a row
    error: open a fix task with a failing test in `engine/tests/pdf_statements.rs`
  - **Anchor**: owner request 2026-12-06 ("displays are correct … for net worth, Cash");
    judge findings on the follow-ups goal, session 2026-12-06

- [ ] Each Wise balance in MoneyWiz equals Wise's live API balance
  - **ID**: wise-live-balance-gap
  - **Tags**: moneywiz, wise, sync, bug
  - **Details**: Found 2026-12-06 by the weekly. At 11:01 the sync showed MoneyWiz Wise USD and
    CAD equal to `api balances wise` to the cent, while the statement files' running balance was
    higher. The 13:05 `edit --fixes` then deleted one start row in each account (USD 2023-10-01,
    CAD 2023-11-22) and set 2 opening balances, so MoneyWiz equaled the files and moved off the
    live balance. The offset equals each account's lowest-ever MoneyWiz balance in `diagnose`,
    so the real balance was likely 0.00 on that day and the files start too high. EUR is equal.
    Setting the live value in `[moneywiz.balances]` makes `edit --fixes --dry-run` plan the 2
    right opening balances, but the sync checks Wise against the files, not that setting, so
    the next sync would add a correction back. (A first read showed a gap of about a third in
    USD and EUR: an agent error, CAD net-worth values compared with live USD and EUR.)
    2026-12-06 15:01: fixed in code (PR 70: a site balance dated on or after the file's beats
    the file's running balance). The 3 live API balances went into `[moneywiz.balances]`;
    `edit --fixes` set 2 opening balances (verified 15 of 15 changes), and the sync dry run
    reads "matches the bank" for Wise USD, CAD and EUR at the live amounts. Left: the
    Success line, equal again next Sunday.
  - **Files**: `engine/src/moneywiz.rs` (balance checks, opening balances), `engine/src/api.rs`
    (Wise balances), `engine/tests/moneywiz.rs`
  - **Acceptance**: a failing synthetic test first: a Wise file whose running balance starts
    too high plus a `[moneywiz.balances]` value; the sync and `edit --fixes` keep MoneyWiz at the
    set value and add no correction toward the file.
  - **Hypothesis**: with a set balance taking priority over a file's running balance, MoneyWiz
    Wise USD and CAD equal the live API balance and stay equal across two syncs.
  - **Measurement**: `bin/cashcast api balances wise` against the "Balance check" column of
    `bin/cashcast moneywiz sync --dry-run`, after `edit --fixes` and again a week later
  - **Success**: all 3 Wise accounts within 0.01 of the live API balance, in account currency,
    on two Sundays in a row
  - **Pivot**: if Wise's own balance on the low day was not 0.00, the files miss a row instead:
    list the rows around that day and find it
  - **Anchor**: ISA 505 (2009), external confirmations: confirm a balance with the holder, not
    only with records derived from it

- [ ] The weekly compares each investment account's live value with MoneyWiz
  - **ID**: investment-live-value-check
  - **Tags**: moneywiz, investments, weekly
  - **Details**: Found 2026-12-06. `moneywiz diagnose` proves share counts and cash against the
    broker files, and net worth equal to the files, but never against the value the broker's
    site shows. Read by hand that day: 4 Wealthsimple accounts differed from MoneyWiz by small
    amounts (price timing, not checked), Sun Life by more (2 funds priced at their last trade),
    and the E*TRADE stock plan is unexplained (MoneyWiz cash equals the statement, but its CAD
    net-worth value is below zero while the site's account value is well above zero).
  - **Files**: `engine/src/moneywiz_invest.rs`, `engine/src/core/cli.rs` (`weekly --balance`),
    `engine/tests/moneywiz.rs`
  - **Acceptance**: `weekly --balance ID=AMOUNT` for an investment account prints MoneyWiz
    value, live value, gap, and the cause it can name (stale price, cash only, missing trade).
  - **Hypothesis**: most gaps are price timing; with prices as of the live read, every
    Wealthsimple and Sun Life gap falls under 0.5 % and E*TRADE's cause is named.
  - **Measurement**: `bin/cashcast weekly --dry-run --balance <account>=<value>` for each
    investment account, on the next Sunday
  - **Success**: every investment account within 0.5 % of its live value, or a named cause
  - **Pivot**: if any gap above 0.5 % has no named cause, compare holdings per symbol
    (shares × price) and fix the first symbol that differs
  - **Anchor**: ISA 505 (2009), external confirmations of balances held by third parties

- [ ] The forecast workbook's formulas agree with the model again
  - **ID**: forecast-workbook-formula-check
  - **Tags**: forecast, bug, workbook
  - **Details**: Found 2026-12-06 by the weekly. `bin/cashcast forecast` exits 1 with "Formula
    check: 61 DIFFERENCES": in every month the workbook's expenses are lower than the model's by
    the same amount, so net cash flow and month-end cash differ from then on. User story US-04
    sets the target at 0 differences. A flat monthly gap points at one expense line the
    workbook leaves out or computes differently (a recent model change not mirrored in the
    workbook formulas).
    2026-12-06 15:00: after the database import (PR 69, PR 72) the check reads "formulas
    match ... to the cent" with both the median and the average method, so the gap came from
    the stale history or the old account names, not from the method. Left: the synthetic
    regression fixture, so a flat expense gap cannot come back unseen.
  - **Files**: `engine/src/forecast/` (workbook writer, `formula.rs`, `verify.rs`),
    `engine/tests/forecast_model.rs`
  - **Acceptance**: a failing synthetic test first: a fixture whose workbook expenses differ from
    the model; then `bin/cashcast forecast` on the owner's data prints "Formula check: 0
    DIFFERENCES".
  - **Hypothesis**: one expense line is missing from the workbook formulas; adding it brings
    the formula check from 61 differences to 0.
  - **Measurement**: `bin/cashcast forecast` ("Formula check" line) and
    `cargo test --manifest-path engine/Cargo.toml --test forecast_model`
  - **Success**: 0 differences on the owner's data and on the fixture
  - **Pivot**: if the gap is not one line, compare the model and workbook month by month per
    line and fix the first line that differs
  - **Anchor**: Panko 1998, "What we know about spreadsheet errors", *Journal of End User
    Computing* 10(2) (cross-check spreadsheet formulas against an independent model)

- [ ] `moneywiz edit --fixes` moves two investment accounts off the bank that matched before it
  - **ID**: fixes-regress-investment-cash
  - **Tags**: moneywiz, bug, investments
  - **Details**: Found 2026-11-29 (month-end session). Before `edit --fixes`, `moneywiz diagnose`
    read "Last day off: none" for 19 of 19 accounts. After it (602 of 602 changes verified),
    two investment accounts read off: a Wealthsimple non-registered account (the fixes added a
    new broker buy dated after the last cash row of the export; the deposit that paid for it is
    not in the export yet, so "MoneyWiz before" goes below zero) and the Sun Life RRSP (MoneyWiz
    cash is now 0.00, which the statements and `[moneywiz.balances]` agree with, but the sync
    still compares it with an older bank cash figure). The fixes plan also skipped the
    `[moneywiz.balances]` line of the non-registered account ("another fix already sets this
    account's opening balance").
    Update 2026-11-29: the Sun Life half is fixed in PR 37 (a plan whose export has no trade
    legs keeps its site balance). Still open: the non-registered account, and a second fixes
    dry run that plans 278 deletes and 277 new trades right after 602 changes were applied (it
    looks like a loop that removes and re-adds the same trades; it was not applied).
    Update 2026-12-06: the delete-and-re-add half is fixed in PR 65: with bank wins, one new
    broker trade made the shares differ before the add, so every row of the fund was
    replaced; the gap now counts after the adds. Still open: the non-registered account.
  - **Files**: `engine/src/moneywiz_edit.rs` (`fold_edits`, `balance_edits`, trades),
    `engine/src/moneywiz.rs` (`bank_balance`, `trades_upto`), `engine/tests/moneywiz_edit.rs`
  - **Acceptance**: a failing synthetic test first: an account matching its bank, a broker buy
    after the export's last cash row; after `edit --fixes` the dry run and `diagnose` still read
    it as matching (the trade waits for its cash leg, as the sync gate already does).
  - **Hypothesis**: accounts that `edit --fixes` moves off the bank fall from 2 (2026-11-29) to 0.
  - **Measurement**: `bin/cashcast moneywiz diagnose` before and after `moneywiz edit --fixes`
    ("Last day off" count), and `cargo test --manifest-path engine/Cargo.toml --test moneywiz_edit`
  - **Success**: the same "none" count before and after the fixes on the owner's data
  - **Pivot**: if a broker trade must be written before its cash leg, add a "waits for cash"
    correction the sync removes once the deposit arrives
  - **Anchor**: Kleppmann 2017, *Designing Data-Intensive Applications*, ch. 7 (keep invariants
    across multi-step writes)

- [ ] The weekly lists exports as stale that were downloaded and collected that day
  - **ID**: weekly-fetch-plan-before-import
  - **Tags**: weekly, bug
  - **Details**: Found 2026-11-29. `bin/cashcast weekly` runs `fetch plan` before the forecast
    imports the inbox, so files `fetch collect` moved in minutes earlier still read "stale"
    (7 of 10 services), and "Not up to date" lists them. A `fetch plan` after the weekly read all
    but PayPal as fresh. 2026-12-06: after `import`, `fetch plan --all` still read TD as stale,
    though the sync's TD QFX files held rows from 2 and 3 days earlier and matched the bank;
    `fetch plan` seems to date TD by its CSV downloads, which name no account. Cause found
    the same day: TD's QFX names no bank, and the download was saved as `td-overview-….qfx`;
    a name that starts with a service id now counts for it (branch
    `fix/fetch-plan-service-named-files`).
  - **Files**: `engine/src/core/cli.rs` (weekly steps), `tests/e2e/us-35-weekly.sh`
  - **Acceptance**: a failing e2e first: a fresh export in the inbox, not yet imported; `weekly`
    does not list it under "Not up to date".
  - **Hypothesis**: false "Export stale" lines on a run right after `fetch collect` fall from 7 to 0.
  - **Measurement**: `scripts/e2e.sh us35` and the "Not up to date" count of the next weekly
  - **Success**: 0 false stale lines
  - **Pivot**: if the import must stay after the forecast, have `fetch plan` read file dates in
    the inbox, not only imported rows
  - **Anchor**: Basili, Caldiera, Rombach 1994 (GQM: measure the state the report claims)

- [ ] A card QFX with today's balance hides a newer CSV row of the same card
  - **ID**: scotia-qfx-hides-csv-row
  - **Tags**: moneywiz, export, scotiabank
  - **Details**: Found 2026-11-29. The Scotia card CSV held a row on the statement's last day.
    After a QFX of the same card (balance as of today, no rows in its range) went into the
    inbox, the sync period ended 3 days earlier, that row left the bank side, `coverage` asked to
    "download 2026-11-24 to 2026-11-29", and `diagnose` read the card off by that row every day.
    The QFX was needed: the card's old QFX balance (2026-11-07) carried forward by CSV rows was
    far from the live site, and the fresh QFX brought the card to the live balance. A replaced
    card and a credit with no row on the site also sit in this month.
    Update 2026-11-29 (later the same day): the card and the Scotia chequing both end on
    2026-11-23 in the sync, although `bin/cashcast import` reads the two new card CSVs to
    2026-11-26. A synthetic test with the same file names, the same alias prefix, the newer CSV
    header (`Associated card number`, no `Balance`), a pending row and an empty QFX keeps the
    2026-11-26 row, so the cause is in the real files' content, not in the layout. Next step:
    a `bin/cashcast columns`-style masked view of which rule drops each row (alias "covered",
    merge, reversal pair), so the cause can be seen without opening the inbox. The statement
    chain also shows 2 unexplained breaks for this card (2025-02-26 → 2025-03-27,
    2025-11-26 → 2025-12-27) and drift on the old chequing …2647 (10 of 15 closings off).
  - **Files**: `engine/src/export.rs` / `engine/src/ofx.rs` (which file owns which days),
    `engine/tests/` (new synthetic QFX + CSV test)
  - **Acceptance**: a failing synthetic test first: a CSV row on day D and a QFX whose range
    starts after D (or holds no rows): the row stays on the bank side.
  - **Hypothesis**: bank rows lost when a QFX joins a CSV fall from 1 to 0.
  - **Measurement**: `bin/cashcast moneywiz coverage` "History gaps" for the Scotia card
  - **Success**: no Scotia card gap after the next sync
  - **Pivot**: if QFX ranges cannot be trusted, let a file own only the days it holds rows for
  - **Anchor**: OFX 2.2 spec, §11.4 (DTSTART/DTEND bound the statement, not every day in it)

- [ ] A sent link MoneyWiz never saved is sent again, even after the plan changed in between
  - **ID**: moneywiz-sent-marked-saved
  - **Tags**: moneywiz, bug, sync
  - **Details**: Found 2026-11-16. `SentList::mark_saved(&links)` (engine/src/moneywiz.rs, at
    load and after each confirm) marks every sent key that is not among the links missing now as
    saved. A balance correction's id holds its gap, so when an inbox change moves the gap for one
    run, the earlier key drops out and is marked saved although MoneyWiz never kept it. When the
    gap comes back, the link reads "sent today already", and from the next day "sent on an earlier
    day … deleted there?": a plain sync never sends it again. On the owner's data a TFSA balance
    correction (owner chose bank wins, 2026-11-16) is stuck this way: run `bin/cashcast moneywiz
    sync --resend` on or after 2026-11-17 (MoneyWiz quit first, then dry-run until the TFSA row
    reads "matches the bank"). Weekly step 2b also does this.
  - **Files**: `engine/src/moneywiz.rs` (`SentList`, `mark_saved`, `sync`), `engine/tests/moneywiz.rs`
  - **Acceptance**: a failing synthetic test first: send a balance link with `fake_app` that does
    not save it, change the inbox so the gap moves for one apply run, restore it; the next day's
    plain sync sends the link again. Rows MoneyWiz did save and the owner deleted still stay "gone".
  - **Hypothesis**: links stuck as "saved" while MoneyWiz lacks them fall from 1 (owner data,
    2026-11-16) to 0, with no row sent twice.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test moneywiz sent_` and,
    on the owner's data, `bin/cashcast moneywiz sync --dry-run` ("sent on an earlier day" count)
  - **Success**: the new test passes and the dry run lists 0 "sent on an earlier day" links that
    MoneyWiz never held
  - **Pivot**: if telling a moved gap from a deletion needs the link's amount, key a second hash
    on the link family (kind and account) instead of patching `mark_saved`
  - **Anchor**: Gray & Reuter 1993, *Transaction Processing*, ch. 10 (idempotent resend after
    an unacknowledged write)

- [ ] The forecast's spending and opening cash match the owner's real accounts
  - **ID**: forecast-spending-double-count
  - **Tags**: forecast, bug, moneywiz
  - **Details**: Found 2026-11-15 by the weekly MoneyWiz sync. After the sync, `bin/cashcast
    forecast` sets monthly expenses well above the owner's `baseline` floor (the last-12-month
    average is about 2.7 times it), so month-end cash falls below zero in every forecast month,
    while `moneywiz diagnose` shows every bank and card account matching the bank. The opening
    balance comes from one Wealthsimple statement file ("Opening balance of
    Chequing-monthly-statement-… comes from the export"). The import also stops at Sep 2026
    ("Jan 2025 to Sep 2026 imported"): `import` reads the MoneyWiz report CSV in the inbox,
    which ends 2026-10-01, and with a MoneyWiz CSV there it skips the live MoneyWiz database
    (playbook `export-csv` step 4). Likely causes of the high spending: the dated Wealthsimple
    downloads (monthly statement, `credit-card-activities-*`) are new accounts to the forecast
    and count again beside the MoneyWiz rows, or transfers to investment and crypto accounts
    count as spending. First check: does `import` read the database once the report CSV is
    older than the newest bank export? 2026-11-16: with every dated Scotia, TD, CIBC and
    Wealthsimple download marked `excluded` (prefix keys), the WAPE fell to 54.6 %.
    2026-11-22 backtest (Jan 2025 to Oct 2026): each line alone misses by about a quarter
    (net salary 24.3 %, extra income 26.2 %, spending excl. rent 23.2 %), so rows no longer
    count twice; net cash flow is their difference and misses by 69.2 %. The biggest misses
    are lumpy Travel and Uncategorized spending, and RSU/ESPP and "other" income that come in
    some months only. The salary floor (`[pay] min_salary`) moves rows between salary and
    other income, so it does not change net cash flow. Next lever: forecast lumpy categories
    and stock-plan income by month of year, not as a flat average.
    2026-11-22 evening: `backtest` now scores every method ("Net cash flow WAPE by method"):
    same month last year 66.4 %, trailing-12 average 69.2 %, median 74.4 %, flat baseline
    75.5 %. Two blends were tried and dropped (pre-registered pivot: none beat 66.4 % by 3
    points): half average + half last 3 months 69.0 %, half average + half same month 66.4 %.
    So the spending method is not the lever. The largest misses by calendar month are in
    extra income (March, September and October, each a month's salary or more): RSU and ESPP money counts only when it
    moves from the stock plan account to cash, and that month varies. Next: model stock-plan
    income at the month it reaches cash (or keep it out of net cash flow until it does).
    Owner, 2026-11-22: from now on every new vest moves to cash as soon as it lands, so the
    vest months in `[extra_income]` are the cash months going forward. Past misses stay in the
    backtest; recheck the WAPE after the next vests (Dec 2026, Jan 2027).
    Judge panel, 2026-11-22 night: rent paid ahead by a card service now counts in the month it
    is due (`[rent] paid_ahead_from_day`). Same history, fresh import: net cash flow WAPE 69.2 %
    to 58.2 % (best method 66.4 % to 57.5 %), Rent 50.3 % to 16.1 %, spending unchanged at
    23.2 %. Mean absolute monthly miss fell 9.5 %. Month end (cumulative) rose 61.3 % to 69.7 %:
    the double and empty rent months had cancelled out, and the forecast's optimistic lean now
    shows (tasks `forecast-salary-point-in-time`, `forecast-spending-low-bias`).
    Follow-ups, 2026-11-22 late: pay known at each origin was dropped by its pivot (net salary
    24.3 % to 30.9 %, net cash flow 58.2 % to 62.4 %). The new Net salary row in "Mean miss by
    calendar month" showed the last month empty: the MoneyWiz CSV the import reads ends on the
    1st. The default window now ends at the last month most active accounts cover: net cash
    flow 58.2 % to 48.3 % (best method, same month last year, 57.5 % to 41.8 %), net salary
    24.3 % to 10.1 %, month end 69.7 % to 58.3 %, mean absolute miss down 24.5 %; spending
    23.2 % to 23.7 %; 9 origins instead of 10. A "damped trend average" method was dropped by
    its pivot (49.2 %, above 47.3 %). Next: refresh the MoneyWiz CSV export (or read the live
    database) so the newest months are in the history.
    2026-12-06: PR 69 and PR 72 make `import` read the MoneyWiz database when its CSV is
    stale (history now Jan 2025 to Nov 2026, rows to 2026-12-05). The owner had renamed 3
    bank and 3 card accounts in MoneyWiz; `[accounts]` and `[balances]` now use the new
    names, and 3 dated download accounts MoneyWiz already holds are `excluded`. Backtest on
    that history (11 origins): net cash flow WAPE trailing-12 average 207.4 %, median 54.7 %,
    flat baseline 54.7 %, same month last year 56.7 %; month end 222.9 % (average) against
    32.8 % (median). `[forecast] method` is now the median (owner rule 2026-12-06: learn from
    the backtest each session). Spending over the last 12 months still averages about 2.8
    times the baseline, and the average method's spending line misses by 115 % (median
    48 %): the biggest category biases are People and Financial, which one-time payments
    drive. Next: list the 12 largest People and Financial rows by month with `totals`-style
    aggregates and decide per group (skip, one-time, or a transfer to an investment account
    that should be `excluded`).
    2026-12-06 evening: cause found for most of the People bias. In two `other` wallet
    accounts, money tagged as salary came in and the same amount left as gifts within a
    day (once with a small fee), so it counted as income and as spending; the forecast
    takes spending from history but extra income from config. `import` now pairs such
    rows (same `other` account, at most 3 days apart, outflow at most 1 % above the
    inflow) and counts neither (34 rows; test
    `money_passing_through_an_other_account_counts_once`). Backtest, same history:
    spending excl. rent 48.2 % to 39.8 %, extra income 46.6 % to 35.4 %, trailing-12
    average method 207.4 % to 79.8 %; net cash flow (median) unchanged at 54.7 %, as
    expected, since the pairs net to zero. Spending over the last 12 months fell from
    about 2.8 to 1.6 times the baseline. Ruled out: dated downloads (all `excluded`) and
    transfers to investment or crypto accounts (they count as invested, not spending).
    Next: one large "Financial" outflow from a cash account in Dec 2025 (owner decides:
    one-time, or a move to an account that should be `excluded`), and the remaining
    People and Travel bias.
  - **Files**: `engine/src/summarize.rs` (classes, roles), `engine/src/forecast/model.rs`
    (opening cash), `engine/tests/classes.rs`, `engine/tests/forecast_model.rs`
  - **Acceptance**: a failing synthetic test first (a bank export that repeats MoneyWiz rows
    counts once); then on the owner's data `bin/cashcast forecast` lists every cash account's
    opening balance, and its 12-month spending average is within 25 % of the MoneyWiz
    spending report for the same months (owner checks the MoneyWiz side).
  - **Hypothesis**: the backtest "Net cash flow" WAPE falls from 71.6 % to 40 % or less once
    each row counts once.
  - **Measurement**: `bin/cashcast backtest` ("Net cash flow" WAPE line)
  - **Success**: WAPE 40 % or less
  - **Pivot**: if WAPE stays above 60 % after removing double counts, the trailing-12 method is
    the cause: try the seasonal method (decision 0012) instead of more de-duplication
  - **Anchor**: Hyndman & Athanasopoulos 2021, *Forecasting: Principles and Practice*, 5.8
    (scale-free accuracy measures such as WAPE/MAPE)

- [ ] The forecast follows a spending level that moved, so the monthly cash flow is 65 % accurate
  - **ID**: forecast-level-shift
  - **Tags**: forecast, accuracy
  - **Details**: Owner goal 2026-11-22: "at least reach 65% accuracy" (the Forecast view's
    monthly cash flow accuracy, 100 % minus the backtest WAPE; now 51.7 %). A new backtest
    line, "Net cash flow WAPE if one line were exact", shows where the miss comes from: an exact
    Travel forecast alone would give 29.8 % (an exact extra income line is not in the top 6).
    Travel was near zero each month until late 2025 and has been large most months since, so
    the trailing-12 average lags the new level for a year. Try methods that follow a moved
    level: the average of the last 6 months, and simple exponential smoothing.
  - **Files**: `engine/src/forecast/model.rs` (`METHODS`, `run`), `engine/src/forecast/backtest.rs`
    (`if_exact`), `engine/src/forecast/mod.rs`, `engine/tests/forecast_model.rs`
  - **Acceptance**: a failing synthetic test first (a category that jumps to a new level is
    forecast near the new level); `backtest` scores the new methods beside the old ones; the
    owner's `[forecast] method` is set to the lowest one (owner said yes, 2026-11-22).
  - **Hypothesis**: a level-following method lowers net cash flow WAPE from 48.3 % to 35 % or
    less, because Travel moved to a higher level a year ago and the 12-month average still
    mixes in the old one.
  - **Measurement**: `bin/cashcast backtest` ("Net cash flow WAPE by method" lines; guard:
    "Month end (cumulative net)" WAPE for the chosen method)
  - **Success**: net cash flow WAPE 35.0 % or lower for the best new method, with month-end
    WAPE not above 58.3 %
  - **Pivot**: above 45 %: a moved level is not the cause; look at Travel planned ahead
    (known trips) instead of history
  - **Anchor**: Hyndman & Athanasopoulos 2021, *Forecasting: Principles and Practice*, 8.1
    (simple exponential smoothing for a level that moves)
  - **Result 1** (2026-11-22): dropped by its pivot. Net cash flow WAPE 50.1 % (last 6 months)
    and 50.8 % (smoothing, 0.3), above 45 %. Spending excl. rent 23.7 % to 19.3-20.2 %, month
    end 58.3 % to 50.9-53.3 %, but an exact Travel line still gives about 32 %: what is left
    is when trips happen, not their level.
  - **Approach 2, pre-registered 2026-11-22**: a "trailing-6 median" method (the median is the
    point forecast that minimizes absolute error, so it fits WAPE; Hyndman & Athanasopoulos
    5.4). Success: net cash flow WAPE 35.0 % or lower, month end not above 58.3 %. Pivot:
    above 45 %, drop it.
  - **Approach 3, pre-registered 2026-11-22**: correct each line by its mean miss over the
    backtest months that ended before the forecast date (model output statistics, Glahn and
    Lowry 1972), scored in `backtest` as a separate line first. Success: net cash flow WAPE
    35.0 % or lower. Pivot: above 45 %, drop it; then 65 % monthly accuracy is out of reach
    from history alone, and the next step is trips planned ahead.
  - **Result 2-3** (2026-11-22): both dropped by their pivots. Last-6-months median 51.5 %
    (month end 84.9 %). Moving each forecast by its own past mean miss made every method worse
    (trailing-12 average 56.1 %, same month last year 64.9 %). Best from history alone: same
    month last year, 41.8 % (58.2 % accurate), but its month end misses by 74.0 % (58.3 % now),
    so the owner's method stays. Kept: the "if one line were exact" backtest line.
  - **Approach 4, pre-registered 2026-11-22**: trips the owner has booked go into
    `cashcast.toml` as planned spending (month, amount, category), like `[extra_income]`.
    History cannot show it, so it is measured forward: "Last saved forecast vs actual" in
    `bin/cashcast backtest` over the next 3 months. Success: Travel's mean absolute miss in
    those months at most half of the backtest's and net cash flow WAPE
    35.0 % or lower. Pivot: Travel miss above 75 % of the backtest's: booked trips are not what
    drives the Travel line; drop it.

- [ ] The owner answers the open invest-plan questions, and the judge loop reaches 10 of 10
  - **ID**: invest-owner-answers
  - **Tags**: invest-plan, owner
  - **Details**: Asked 2026-11-09, parked by the owner. Done already: `high_interest_debt = 0`
    in `[invest]`; ETH is sold (Kraken shows none). Open:
    1. Set `target_equity = 1.0` (all stocks)? The owner wants 8-10% a year; FP Canada 2026
       planning returns give about 6.5% for all stocks and 5.8% for 80%, so no diversified mix
       expects 8-10%. Closer levers: all stocks, RRSP room, refill the reserve first.
    2. May the agent read investment market values from Wealthsimple in Chrome (read only) and
       record them with `bin/cashcast api record wealthsimple`, plus `prices_as_of`?
    Then run judge panel 17 (workflow script `invest-panel-14`, copies in the session scratchpad)
    and fix until all 10 judges say NOTHING-TO-IMPROVE. Panel 16: 8 of 10.
  - **Files**: `private/profile.toml` (`[invest]`), `engine/src/invest_plan.rs`
  - **Acceptance**: both answers in the profile; `bin/cashcast strategy --section invest-plan` prices
    every holding; a panel returns 10 NOTHING-TO-IMPROVE.
  - **Hypothesis**: judge findings fall from 2 (panel 16) to 0 within two panels.
  - **Measurement**: the panel workflow's verdict count
  - **Success**: 10 of 10 NOTHING-TO-IMPROVE
  - **Pivot**: findings stay at 2+ for three panels → change the judge brief, not the engine
  - **Anchor**: FP Canada 2026 Projection Assumption Guidelines

- [ ] `strategy --section` rejects or maps an unknown section name instead of printing nothing
  - **ID**: strategy-invest-plan-section
  - **Tags**: invest-plan, bug, cli
  - **Details**: Found 2026-11-14. `bin/cashcast strategy --section invest-plan` prints only the
    net total, the monthly review and the dated checklist, with no "Investment moves" heading.
    The section id is `invest_plan` (underscore, `engine/src/strategy/mod.rs` `PORTED`), and
    `--section invest_plan` works. `--section` accepts any text, and `plan::document`
    (`engine/src/strategy/plan.rs`) keeps only exact id matches, so an unknown or hyphenated
    name is dropped with no message. The command name `invest-plan` (hyphen) makes the mistake
    easy. The task `invest-owner-answers` uses the broken form in its Acceptance.
  - **Files**: `engine/src/core/commands.rs` (`--section` choices or a hyphen alias),
    `engine/src/core/cli.rs`, `engine/src/strategy/plan.rs`,
    `engine/tests/app_strategy_sections.rs`
  - **Acceptance**: a failing test first; then `strategy --section invest-plan` either prints
    "Investment moves: ranked, with evidence" on the fixture (hyphen alias) or exits non-zero
    and lists the valid section ids. Every id in `PORTED` still works.
  - **Hypothesis**: `--section` names that print no section and no error fall from every unknown
    name to 0.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test app_strategy_sections section_filter`
    (new test: each `PORTED` id prints its heading; `invest-plan` and a made-up name print the
    section or an error, never neither)
  - **Success**: 0 names print neither the section nor an error
  - **Pivot**: if aliases clash with existing ids, drop aliases and only reject unknown names
  - **Anchor**: Nielsen 1994, heuristic 1 (visibility of system status): a filter that silently
    shows nothing misleads the user

- [ ] The tax section phases down the federal basic personal amount for high incomes
  - **ID**: tax-bpa-phase-down
  - **Tags**: tax, strategy, bug
  - **Details**: Found 2026-11-14. `income_tax` in `engine/src/strategy/tax.rs` always uses
    `basic_personal_amount` (16,452). CRA shrinks it toward `basic_personal_amount_min` (14,829)
    as net income goes from 181,440 to 258,482, and uses 14,829 at or above 258,482
    (`knowledge/data/tax_ca_2026.toml` already holds both). So above 181,440 cashcast's federal
    tax is too low: by up to about $227 (1,623 × 14%) at and above 258,482. Inside the band its
    marginal rate is also about 0.29 points too low, which skews the RRSP refund and
    capital-gain numbers it prints. Not covered by this task: Yukon mirrors the federal
    phase-down, and Manitoba's credit phases out between 200,000 and 400,000 (same file).
  - **Files**: `engine/src/strategy/tax.rs`, `engine/tests/app_strategy_math.rs`, parity goldens
    that print tax (`--record` after the fix)
  - **Acceptance**: a failing test first. On synthetic Ontario salaries the federal credit uses:
    16,452 at 150,000; 16,452 − (200,000 − 181,440) / (258,482 − 181,440) × 1,623 at 200,000;
    14,829 at 300,000.
  - **Hypothesis**: the gap between cashcast's tax and a CRA-rule reference falls from up to
    about $227 per income (0 at 150,000) to under $1 at all three incomes.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test app_strategy_math bpa`
    (new test, three synthetic incomes: 150,000, 200,000, 300,000)
  - **Success**: all three match the reference within $1 of tax
  - **Pivot**: if other provinces' credits break, scope the fix to the federal credit only and
    file the provincial ones apart
  - **Anchor**: CRA, Federal income tax and benefit guide, line 30000 (basic personal amount
    reduction for net income over the 4th bracket threshold)

- [ ] The owner sets up real data for every MoneyWiz account of the last two years
  - **ID**: real-data-setup
  - **Tags**: connectors, moneywiz, owner
  - **Details**: Code shipped 2026-11-03: stable Wise names (`wise-<CUR>.csv`), Kraken fiat legs as MoneyWiz
    rows, `api download etrade` (transactions JSON), the Tinkoff reader (`tinkoff-csv`) and 24-month
    playbook steps. Owner choice: banks without a personal API use the browser robot, never an aggregator.
    Steps, with the owner at the keyboard: (1) link in `cashcast.toml` `[moneywiz.accounts]`: the three Wise
    accounts to `wise-CAD`, `wise-USD`, `wise-EUR`, and Kraken to `Kraken CAD`; delete the old dated
    `wise-*-2026-*.csv` files in the inbox; (2) `api download wise`; (3) E*TRADE: the owner adds the keys,
    runs `api etrade-auth`, then `api download etrade`; (4) Kraken: `api download kraken`; (5) the
    `fetch-exports` run for CIBC, TD, Scotiabank (incl. TFSA), Wealthsimple, Sun Life and Tinkoff, 24 months;
    confirm the Tinkoff header with `bin/cashcast columns`; (6) `moneywiz sync --dry-run`, then `moneywiz sync`.
    Casa, Telegram Wallet and Modulbank Eur stay hand-entered (crypto only or no export; inactive since 2025).
  - **Blocked**: owner step (password manager approvals, 2FA, API keys in `.env`).
  - **Files**: `private/users/*/cashcast.toml` (owner), `connectors/playbooks/`
  - **Acceptance**: `moneywiz coverage` shows a Source for every active non-cash account, back to 2024-11.
  - **Hypothesis**: last-12-month coverage rises from 12.5 % (270 of 2,166 rows) to 70 %+.
  - **Measurement**: `bin/cashcast moneywiz coverage`
  - **Success**: 70 %+
  - **Pivot**: under 40 % → the sites cap history; use statement PDFs or accept the cap per account
  - **Anchor**: Kitchenham, Dybå, Jørgensen 2004 (evidence-based SE)

- [ ] The owner records the first real-use Proof numbers
  - **ID**: proof-real-use-outcomes
  - **Tags**: proof, docs, privacy, owner
  - **Details**: Since 2026-11-01 `review` logs `forecast_scored` and each strategy run logs `cashback_scored`
    (counts and a ratio only). `cashcast-engine proof field` turns them into the two README outcome rows.
  - **Blocked**: owner step. After 2 monthly reviews, run
    `engine/target/release/cashcast-engine proof field --private private` in Terminal, then `... proof render`, and commit
    `docs/proof/metrics.json` and `README.md`.
  - **Files**: `docs/proof/metrics.json`, `README.md`
  - **Acceptance**: both outcome rows show a number with kind `real use`, and no amount leaves `private/`.
  - **Hypothesis**: the miss rate falls under 50 % and the cash-back ratio is at least 1.05 on real use.
  - **Measurement**: `jq .field docs/proof/metrics.json`
  - **Success**: both rows show `real use` values after 2 monthly reviews
  - **Pivot**: the owner declines to commit field totals → keep `not measured yet` and drop the outcome claims
  - **Anchor**: Kohavi, Tang, Xu 2020 (trustworthy online experiments: measure the outcome, not a proxy)

- [ ] Users can run the MoneyWiz sync on their real MoneyWiz store
  - **ID**: moneywiz-real-store
  - **Tags**: engine, connectors, moneywiz
  - **Details**: `engine/src/moneywiz.rs` reads the Core Data layout that open-source readers document,
    tested only on synthetic stores. The owner runs `bin/cashcast moneywiz status` and
    `bin/cashcast moneywiz sync --dry-run` on their Mac. The agent reads only the aggregate report. If the
    reader refuses the layout or counts look wrong, fix it with a synthetic store of the same shape. Then run
    one `moneywiz sync` and confirm "MoneyWiz saved N of N". Also confirm that the transfer link honours `date`
    and `description`, which the MoneyWiz docs do not list.
  - **Files**: `engine/src/moneywiz.rs`, `engine/tests/moneywiz.rs`, `connectors/moneywiz.toml`
  - **Acceptance**: status lists every MoneyWiz account with the right transaction count; a sync leaves
    0 rows to add; `connectors/moneywiz.toml` `confidence` becomes "verified".
  - **Hypothesis**: Picking columns by entity name and value counts reads the owner's store without a
    code change.
  - **Measurement**: `bin/cashcast moneywiz status` transaction counts vs the MoneyWiz account list (owner compares)
  - **Success**: every account's count matches, and the second dry run shows 0 to add
  - **Pivot**: the layout is refused or counts differ after two fixes → read through a MoneyWiz CSV export
    instead and keep the URL-scheme writer
  - **Blocked**: checked 2026-11-01: `moneywiz status` reads the real store (every account listed). Left: one
    live `moneywiz sync` after `moneywiz-history-exports`, and the transfer `date`/`description` check.
  - **Anchor**: owner goal 2026-10-19 ("record only cash; one command updates everything")

- [ ] The inbox holds a full history export of every active bank and card, so MoneyWiz needs no typing
  - **ID**: moneywiz-history-exports
  - **Tags**: moneywiz, connectors, browser, owner
  - **Details**: `bin/cashcast moneywiz coverage` on 2026-11-01: 0 % of the MoneyWiz rows (not cash) of the
    last 12 months are covered. The inbox holds about one month of Scotiabank and TD rows, and no export is
    linked to a MoneyWiz account. Steps on the Mac: (1) download, with the browser, the longest history each
    bank allows for every active account: CIBC (OFX), TD (CSV), Scotiabank (CSV), Wealthsimple (monthly
    statement CSV), and Wise through `api download wise`; (2) run `moneywiz coverage` and show the owner the
    "Suggested links" lines; (3) with the owner's yes in chat, add them to `cashcast.toml`; (4) run coverage again.
  - **Files**: `private/users/<you>/cashcast.toml` (owner's yes), `connectors/playbooks/*.md` (fix any wrong step)
  - **Acceptance**: `moneywiz coverage` shows each active bank and card account with a source and no "no export" gap.
  - **Hypothesis**: with full exports and links, coverage of the last 12 months rises from 0 % to at least 95 %.
  - **Measurement**: `bin/cashcast moneywiz coverage` (the "Coverage, last 12 months" line; `moneywiz_coverage` events)
  - **Success**: at least 95 % covered in the last 12 months
  - **Pivot**: under 60 % after all exports are linked → the gap is matching, not exports: work on
    `moneywiz-match-rate` first
  - **Blocked**: owner, deferred on 2026-11-06 ("History: later"). Needs owner sign-ins in the browser back to
    2023-09-30 (`[moneywiz] since` is set to that day); the owner confirms the account links in chat.
  - **Anchor**: owner goal 2026-11-01 ("stop entering data (besides cash) into my moneywiz")

- [ ] MoneyWiz rows the owner typed pair with the bank rows they stand for
  - **ID**: moneywiz-match-rate
  - **Blocked**: after `moneywiz-history-exports` (needs a full real export history to read the match table).
  - **Tags**: engine, moneywiz
  - **Details**: on 2026-11-01, with the suggested links, the match table showed 0 of 8 rows paired for one card
    export and 0 of 3 for one chequing export; every unpaired row had no MoneyWiz row alike within 30 days
    ("nothing alike"), and only 2 had one within 1.00. The sample is one month. With `moneywiz-history-exports`
    done, read the match table again; if "nothing alike" stays high, check (with counts only) whether the owner
    types one row per several bank rows, other dates, or another account, and teach `plan` that pattern with a
    synthetic test. Never pair on a guess: unclear pairs stay conflicts.
  - **Files**: `engine/src/moneywiz.rs`, `engine/src/moneywiz_coverage.rs`, `engine/tests/moneywiz.rs`
  - **Acceptance**: the match rate per linked export is at least 90 %, and conflicts are under 2 % of bank rows.
  - **Hypothesis**: the low rate comes from one or two typing patterns of the owner; handling them lifts the
    match rate per export from under 60 % to at least 90 %.
  - **Measurement**: `bin/cashcast moneywiz coverage` ("Match rate per export" table)
  - **Success**: at least 90 % on every linked export with 30 or more bank rows
  - **Pivot**: still under 60 % after two patterns → the owner's old rows are not bank rows; set `[moneywiz]
    since` to the day the owner stops typing, so only new rows are compared
  - **Anchor**: Christen 2012, *Data Matching* (record linkage: blocking, then pairwise scores, clerical review of ties)

- [ ] Two separate banks get connectors so their MoneyWiz rows sync
  - **ID**: moneywiz-bank-connectors
  - **Blocked**: owner step: a real export from the card's bank, so `bin/cashcast columns` can learn its layout.
  - **Tags**: moneywiz, connectors
  - **Details**: `moneywiz coverage` marks two accounts out of scope until they have connectors (owner,
    2026-11-02): a virtual card at a separate bank (63 rows in the last 12 months) and a Russian bank account
    (27 rows). The Russian bank (Tinkoff) has a connector and reader since 2026-11-03; the card is left. Per bank: learn its export (CSV or OFX) with `bin/cashcast columns`, add `connectors/<id>.toml`
    and `connectors/playbooks/<id>.md`, a reader in `engine/src/export.rs` if no existing format fits, a canary
    fixture and a test. Then move the account from `[moneywiz.out_of_scope]` to `[moneywiz.connectors]` in the
    owner's `cashcast.toml` (the account names live only there).
  - **Files**: `connectors/*.toml`, `connectors/playbooks/`, `engine/src/export.rs`, `engine/tests/formats.rs`
  - **Acceptance**: both accounts show a linked export in `moneywiz coverage`, and `moneywiz sync --dry-run`
    pairs their rows.
  - **Hypothesis**: both banks export a format an existing reader (OFX or generic CSV) reads, so a connector
    file and a link cover 80 %+ of their 90 recent rows.
  - **Measurement**: `bin/cashcast moneywiz coverage` (covered share of the two accounts, last 12 months)
  - **Success**: 80 % or more covered for each account
  - **Pivot**: a bank offers no export at all → keep it out of scope with that reason
  - **Anchor**: owner request 2026-11-02 ("add a task to implement sync later")

- [ ] Users can edit MoneyWiz rows and categories in place on their real store
  - **ID**: moneywiz-edits-real-store
  - **Tags**: moneywiz, privacy
  - **Details**: `bin/cashcast moneywiz edit` and `fixes = "edit"` work on synthetic stores with a fake writer.
    Left: one category add and one memo change through `moneywiz edit` (the copy test, then a live run), then
    "Up to Date" in MoneyWiz sync and the change on a second device. If the writer fails, `moneywiz probe --ui`
    names the fallback (the window through Accessibility).
  - **Research**: 2026-10-20 on the Mac. The writer compiles with swiftc 6.4 and needs no change. The installed
    model is MoneyWizDataModel 48 with the checksum moneywiz-tools verified (app 2026.38.1 build 452 is newer than
    their 2026.32.1; the probe now says so instead of "no"). Every key the writer uses exists; `CategoryAssigment`
    has no GID or objectCreationDate (the writer sets those only when present); the required `assigmentNumber`
    and `displayOrder` default to 0. The engine's column names match moneywiz-tools' field mappings. Risk:
    `Account.ballance` is a stored running balance that amount and opening-balance edits do not update; check
    the account balance in MoneyWiz after the first amount edit, before `fixes = "edit"`.
  - **Blocked**: owner steps first. 1. Write `private/inbox/moneywiz-edits.toml` with a `[[category]] add =
    "cashcast test"` and one `[[row]]` with `set_memo` (playbook `edit-in-place`). 2. Add `[moneywiz]` with
    `writer = "core-data"` to `private/cashcast.toml`. 3. In Terminal: `bin/cashcast consent grant local:moneywiz`.
    4. Open MoneyWiz. Then the agent runs `moneywiz probe --ui`, `moneywiz edit --dry-run` and `moneywiz edit`
    (copy test), the owner adds the printed `writer_checksum`, and the agent runs the live write.
  - **Resume**: `/next-task moneywiz-edits-real-store` after the four owner steps
  - **Files**: `engine/moneywiz-writer/MoneyWizWriter.swift`, `engine/src/tasks/moneywiz_app.rs`, `engine/src/moneywiz_edit.rs`
  - **Acceptance**: a live `moneywiz edit` reports "Verified N of N changes", MoneyWiz opens without errors, and a
    second device shows the edited row and the new category after sync.
  - **Hypothesis**: Saving through MoneyWiz's own Core Data model with persistent history (as moneywiz-tools does
    for payees) also syncs amount, category and category-tree edits.
  - **Measurement**: verified changes per run, and the edited rows on a second device after sync (owner checks)
  - **Success**: 10 edits of each kind apply over 3 runs with 0 sync conflicts and 0 MoneyWiz errors
  - **Pivot**: a sync conflict, a crash, or edits that never reach the second device → restore the backup, set
    `fixes = "adjust"`, and build the Accessibility window driver instead
  - **Anchor**: owner goal 2026-10-19; decision 0007; marcomc/moneywiz-tools `doc/LIVE-WRITE-COMPATIBILITY.md`

- [ ] Run a MoneyWiz category migration and its rollback on the real store
  - **ID**: moneywiz-categories-real-store
  - **Tags**: moneywiz, privacy
  - **Details**: `bin/cashcast moneywiz categories` reads the real store (2026-11-01: 145 categories, types right:
    salary shows as income). `suggest`, `migrate` and `rollback` work on synthetic stores with a fake writer.
    Left: the first suggested migration on the real store, then its rollback. Also add `--user alex moneywiz
    categories` to `tests/parity/commands.txt` (the Rust port session owns that file).
  - **Blocked**: after `moneywiz-edits-real-store` (the writer's first live run and `writer_checksum`). Owner steps:
    1. `bin/cashcast moneywiz categories suggest`, then review `inbox/moneywiz-migrations/0001-suggested.toml`.
    2. `bin/cashcast moneywiz categories migrate --dry-run`, then `migrate`.
  - **Resume**: `/next-task moneywiz-categories-real-store` after step 2
  - **Files**: `engine/src/moneywiz_categories.rs`, `engine/src/tasks/moneywiz_app.rs`, `engine/moneywiz-writer/MoneyWizWriter.swift`
  - **Acceptance**: `migrate` reports "Recorded … as applied", `rollback` reports "Rolled back …", and
    `moneywiz categories` shows the first tree fingerprint again; MoneyWiz sync shows Up to Date both times.
  - **Hypothesis**: numbered migrations with a computed inverse change the tree with no manual fix-up: the tree
    fingerprint after `rollback` equals the one before `migrate`.
  - **Measurement**: `bin/cashcast moneywiz categories` "Tree:" line before `migrate` and after `rollback`, and
    `moneywiz_migrate` events with `result: ok`
  - **Success**: same fingerprint, 0 failed `moneywiz_migrate` events over 2 migrations
  - **Pivot**: a fingerprint that differs after rollback, or a sync conflict → restore the backup, and keep
    category changes to one `moneywiz edit` at a time
  - **Anchor**: owner goal 2026-11-01; decision 0012; Fowler, "Evolutionary Database Design" (reversible migrations)

- [ ] Confirm the bank and broker export layouts against real exports
  - **ID**: confirm-export-formats
  - **Tags**: engine, connectors, privacy
  - **Details**: The Scotiabank CSV, TD CSV, Wealthsimple statement, E*TRADE stock-plan and Casa layouts were
    built from public docs and marked "best guess" or `confidence = "estimate"` in `connectors/*.toml`. The owner
    drops one real export per service into their inbox and runs `bin/cashcast import`. The agent reads only the
    report's per-file format label and unreadable-row count. It never opens the files. A mismatch is fixed with a
    synthetic fixture of the same shape (red/green), never the real values.
  - **Files**: `engine/src/export.rs`, `engine/src/ledger.rs`, `engine/tests/`, `connectors/*.toml`
  - **Acceptance**: every service's real export imports with its own format label and 0 unreadable rows; the
    connector's `confidence` becomes "verified".
  - **Hypothesis**: Header detection built from public docs already reads at least 4 of the 6 layouts; fixing
    the rest takes at most one header-alias change each.
  - **Measurement**: `bin/cashcast import` → per-file `format` and the "unreadable rows" check (aggregates only)
  - **Success**: 6 of 6 layouts read with 0 unreadable rows
  - **Pivot**: a layout still fails after two alias fixes → ask the owner for `agent:raw-row` consent and one
    `first-error` row, or treat that service as playbook-only
  - **Blocked**: checked 2026-10-26: owner at the keyboard to approve 1Password logins and enter 2FA codes; then run the fetch-exports skill (`bin/cashcast fetch plan --all`).
  - **Anchor**: Basili, Caldiera, Rombach 1994 (GQM); owner request 2026-10-18

- [ ] The owner labels the judge cases, so the local judge's agreement is measured
  - **ID**: judge-evals-agreement
  - **Tags**: evals, owner
  - **Details**: The judge cases run on the local Ollama model (`qwen3:14b`) since 2026-10-21: 7 of 7 judge cases
    passed in the first real run. Agreement with the owner is still unmeasured: every entry in `evals/labels.yaml`
    says "owner: fill in". Since 2026-10-25 each case also has a deliberately bad answer (`<id>-bad`, 70 labels in
    all on 2026-12-22), and the eval run fails a judge that passes one.
  - **Blocked**: checked 2026-12-22: all 70 entries still say "owner: fill in". Owner step first. Fill `pass` or
    `fail` per case in `evals/labels.yaml`, then run
    `evals/run.sh --agreement` in Terminal (the agent sandbox blocks local ports).
  - **Files**: `evals/labels.yaml`, `evals/cases/`, `evals/run.sh`
  - **Acceptance**: `evals/run.sh --agreement` prints k of n with n ≥ 14 (a good and a bad response per case).
  - **Hypothesis**: A local 14B judge agrees with the owner's own labels on at least 5 of 7 judge cases.
  - **Measurement**: `evals/run.sh --agreement` (judge verdicts vs `evals/labels.yaml`)
  - **Success**: ≥ 5/7 agreement on good responses and ≥ 5/7 on bad ones
  - **Pivot**: < 4/7 → keep these cases human-graded and use the judge only for regression diffs
  - **Anchor**: Zheng et al. 2023 (LLM-as-a-judge agreement with human labels)

- [ ] Users can read all their Notion finance pages in cashcast, and Notion holds none of it
  - **ID**: notion-real-export
  - **Tags**: notion, privacy, web
  - **Details**: `bin/cashcast notion import` and the Documents view are tested on a synthetic export only. The
    owner's Notion Finances tree has these sections (read-only check on 2026-10-19):
    - Credit Cards & Banking Plan
    - Banks (banks comparison, best credit cards)
    - Taxes (taxable income, 2025 taxes, deductibles, GST/HST, consultations, past years)
    - Crypto (exchanges, records)
    - Investments
    - Budgets (monthly, annual, proposals)
    - Pre-arrival archive
    On the Mac: in Notion, open Finances → ••• → Export (Markdown & CSV, include subpages, folders for
    subpages). Then run `bin/cashcast notion import ~/Downloads/<export>.zip --delete-source`. The agent reads
    only the printed counts. If a page or table is missing or renders badly, fix the importer with a synthetic
    export of the same shape (never the real file). Then the owner decides whether to archive the Notion copy.
    Never fetch the pages through the Notion connector: their text would pass through the model provider.
    While the web app is open, also check Home, Plan ahead and Forecast with real data (redesign of
    2026-10-19, `docs/design.md`); fix layout issues with the synthetic fixture.
  - **Files**: `engine/src/docs.rs`, `web/src/views/Documents.tsx`, `web/src/markdown.tsx`, `tests/e2e/us-15-notion.sh`
  - **Acceptance**: the import counts match the export (every page and table), 0 are skipped as "unsafe path",
    and the owner finds no page that reads worse than in Notion.
  - **Hypothesis**: The importer reads a real Notion export without a code change.
  - **Measurement**: `notion_import` event counts vs the number of pages and databases in the Notion tree
  - **Success**: every page and table arrives in the first or second import
  - **Pivot**: a Notion export shape the importer cannot read after two fixes → import the Notion HTML export instead
  - **Blocked**: checked 2026-10-26: owner at the keyboard to approve 1Password logins and enter 2FA codes; then run the fetch-exports skill (`bin/cashcast fetch plan --all`).
  - **Anchor**: owner goal 2026-10-19 ("fully migrate … Notion documents … super private"); decision 0008

- [ ] The Sunday sync keeps investment accounts in MoneyWiz in step
  - **ID**: moneywiz-investment-sync
  - **Tags**: moneywiz, investments, weekly
  - **Details**: The owner wants every account in MoneyWiz current each Sunday (2026-11-16).
    `moneywiz coverage` shows the investment accounts (Wealthsimple TFSA, FHSA and
    non-registered, E*TRADE, Scotiabank TFSA) at 0 % covered: `ledger.rs` reads their exports
    for holdings, but no reader turns them into MoneyWiz rows. Add that path (buys, sells,
    contributions, dividends, fees as MoneyWiz investment rows), linked like the cash accounts.
    Until it lands, the weekly "Not up to date" list should name these accounts.
  - **Files**: `engine/src/ledger.rs`, `engine/src/moneywiz.rs` (plan, links),
    `engine/moneywiz-writer/` (investment transactions), `engine/tests/moneywiz.rs` (synthetic
    fixture with canaries)
  - **Acceptance**: a failing test first (a synthetic Wealthsimple TFSA statement makes 0
    MoneyWiz rows); then a dry run on the owner's Mac lists the missing investment rows, and a
    real sync brings each linked investment account to "matches the bank".
  - **Hypothesis**: last-12-month coverage of the five investment accounts rises from 0 % to at
    least 90 %, so the Sunday run keeps them current with no hand entry.
  - **Measurement**: `bin/cashcast moneywiz coverage` (the "Last 12 months · Covered" column for
    those accounts), run by the owner in Terminal
  - **Success**: at least 90 % covered for each of the five, and 0 amount differences in
    `moneywiz sync --dry-run`
  - **Pivot**: if MoneyWiz's investment model cannot hold a row type through Core Data (decision
    0007), sync balance adjustments per account instead of single trades
  - **Anchor**: Basili, Caldiera, Rombach 1994 (GQM); decision 0007

- [ ] The owner's first real `fetch run` passes on each bank, card and broker site
  - **ID**: scripted-downloads-live
  - **Tags**: privacy, fetch, playwright, owner
  - **Details**: The scripts in `fetchers/src/sites/` follow the playbooks and pass on synthetic
    pages, but no script has met a real site yet. The owner runs, in Terminal:
    `bin/cashcast config set fetch.scripts all`, `bin/cashcast consent grant actions:site-fetch`,
    adds `[fetch.<service>]` `username`/`password` as `op://` references and
    `[fetch.<service>.accounts]` (last 4 digits = profile id) to `cashcast.toml`, then
    `bin/cashcast fetch run --headed` once (passkeys and codes). Each stop names the step; the
    agent fixes the site file from `bin/cashcast fetch shape <service>` (masked shape, no text).
    Then the weekly runs `fetch run` first and the agent's browser steps fall away.
  - **Files**: `fetchers/src/sites/*.ts`, `fetchers/test/site-fixtures.ts`,
    `connectors/playbooks/*.md`
  - **Acceptance**: on the owner's Mac each of the 8 services ends "done" once, the next
    `moneywiz sync --dry-run` reads those banks as matching, and `transfers` plans from
    `site-balances.json` with no typed `--balance`.
  - **Hypothesis**: bank, card and broker pages the model sees per weekly run fall from the
    2026-12-06 baseline to 0, with at most 1 passkey touch per service per run.
  - **Measurement**: `fetch_run` events in `logs/events.jsonl` (service, result, reason,
    verified, refused); the count of Chrome tool calls on finance sites in the weekly transcript
  - **Success**: 2 Sundays in a row with every enabled service "done" and 0 agent browser calls
    on finance sites
  - **Pivot**: if a site blocks the automated Chrome twice, mark it a hand step for the owner in
    `connectors/<id>.toml` (no evasion); if Wealthsimple's passkey cannot run there, try the
    unofficial GraphQL route the owner approved on 2026-12-06
  - **Anchor**: Saltzer and Schroeder 1975, "least privilege"; `docs/decisions/0018-scripted-downloads.md`

- [ ] Every inbox file is read, or named as a known gap with its cause
  - **ID**: inbox-files-not-read
  - **Tags**: import, pdf, bug
  - **Details**: Found 2026-12-06 by the weekly. `import` leaves 8 files "NOT READ": 4 Scotia
    Visa statement PDFs (statement periods ending 2025-03-26, 2025-12-26 and 2026-11-26 twice)
    with "the balances do not add up", and 4 CSVs with no header row (3 Casa exports, one
    Wealthsimple card statement CSV). `moneywiz coverage` still reads 100 %, so other
    downloads hold those rows, but an unread file is a silent gap. `bin/cashcast columns`
    for the 2026-11-26 PDF hints: "the sum matches with: balances on lines 29 and 21, rows
    from line 57 on left out; balances on lines 29 and 21, the amount on line 35 added".
    Lines 61 and 62 sit in the REF.# column with a "$9.9 -" amount and are not read as rows.
  - **Files**: `engine/src/pdf.rs` (Scotia card summary, rows), `engine/src/export.rs` (header
    detection), `engine/tests/pdf_statements.rs`
  - **Acceptance**: a failing synthetic test first for the Scotia layout (a statement whose
    balances add up only with the line-35 style amount); then `import` on the owner's data
    lists 0 Scotia PDFs as NOT READ, and each CSV left is either read or listed under
    `[moneywiz.not_tracked]` with its cause.
  - **Hypothesis**: the reader misses one kind of statement line (a credit or an installment
    row printed in the summary box); reading it makes all 4 PDFs add up.
  - **Measurement**: `bin/cashcast import` ("NOT READ" count) and
    `cargo test --manifest-path engine/Cargo.toml --test pdf_statements`
  - **Success**: 0 Scotia PDFs NOT READ; the 4 CSVs read or named
  - **Pivot**: if the 4 PDFs fail for different reasons, fix the one with the most rows first
    and file the rest apart
  - **Anchor**: ISA 500 (2009), audit evidence: completeness of the population read

## P2

- [ ] A local model answers the rows the category rules skip or only guess
  - **ID**: categorize-local-model-fallback
  - **Tags**: evals, moneywiz, categories
  - **Details**: Use the local route in `config/models.yaml`; pick the model by measurement. Rows
    never leave the computer. Score it on the same made-up set, one more column.
  - **Blocked**: after `categorize-scored-test-set` (a person checks the rows, and the owner's private
    check says whether the rules already score 85 % or better with few rows unanswered).
  - **Hypothesis**: rules plus a local model beat rules alone by 15 points or more on heldout rows.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test categorize_eval -- --nocapture`
  - **Success**: at least +15 points right on heldout, with wrong rows up by at most 10 points.
  - **Pivot**: stop if the gain is under 5 points, the model's picks are right under 60 % of the time,
    or one row takes over 5 seconds.
  - **Anchor**: Kapoor and Narayanan 2023, leakage in machine-learning evaluation (keep a held-out part).

- [ ] The category score covers the paths it skips, and a row change runs it
  - **ID**: categorize-eval-coverage
  - **Tags**: evals, moneywiz, categories, tests
  - **Details**: Found in review of the first scored set. The made-up rows never reach three paths:
    a new pick for a row cashcast categorized before, the category column of a bank file, and the
    account fallback with more than one account. `scripts/changed-tests.sh` does not map
    `evals/categorize/rows.csv` to its test.
  - **Files**: `evals/categorize/rows.csv`, `engine/tests/categorize_eval.rs`, `scripts/changed-tests.sh`
  - **Hypothesis**: covering the three paths and mapping the rows catches a break that passes today.
  - **Measurement**: `scripts/changed-tests.sh` for a change to the rows, and a deliberate break in
    each of the three paths, then the `categorize_eval` test.
  - **Success**: the rows map to `engine:categorize_eval`, and each of the three breaks changes the
    printed score or fails the test.
  - **Pivot**: if a path cannot be reached from a MoneyWiz database and a bank file, cover it with a
    unit test instead.
  - **Anchor**: Kapoor and Narayanan 2023, leakage in machine-learning evaluation (keep a held-out part).

- [ ] The forecast's spending test moves when spending is a fixed plan
  - **ID**: forecast-spending-sensitivity-zero
  - **Tags**: engine, forecast, tests
  - **Details**: Found 2026-12-22 on real data. `bin/cashcast forecast` prints "Spending (excl. rent): +0 | +0"
    under Sensitivity. `sensitivities` in `engine/src/forecast/mod.rs` scales only the spending history.
    When the profile sets a fixed monthly spending, the forecast uses that number and ignores the
    history, so the test changes nothing. The reader learns that spending does not matter.
    Scale the fixed plan too.
  - **Files**: `engine/src/forecast/mod.rs`, `engine/tests/forecast_model.rs`
  - **Acceptance**: with a fixed plan, 10 % more spending lowers the total to invest
  - **Hypothesis**: scaling the number the forecast really uses gives a non-zero effect in both modes
  - **Measurement**: a new test with a fixed plan and one with history only
  - **Success**: both tests show an effect with the right sign
  - **Pivot**: if the plan reaches the model in more than one place, scale the monthly expense rows
  - **Anchor**: Saltelli et al. 2008, Global Sensitivity Analysis: The Primer

- [ ] One number answers "how much can I invest today"
  - **ID**: one-invest-today-number
  - **Tags**: engine, strategy, forecast, tests
  - **Details**: Found 2026-12-22 in the review of PR 125. The forecast's "Can invest today" is the smaller
    of the reserve's spare cash and the first forecast month. The reserve section prints its own spare
    cash. Both are zero while cash is under the floor. They can differ when a later month dips.
    Print the smaller one in both places, and say which month limits it.
  - **Files**: `engine/src/strategy/reserve.rs`, `engine/src/strategy/cash.rs`,
    `engine/src/strategy/forecast.rs`
  - **Acceptance**: no report shows two different amounts to invest today
  - **Hypothesis**: one shared function leaves 0 pairs of different amounts
  - **Measurement**: a new test with spare cash today and a dip next month
  - **Success**: reserve, forecast, investment plan and web show the same amount
  - **Pivot**: if the reserve must stay independent of the forecast, name its line "spare cash now"
  - **Anchor**: decision 0020 (one cash definition)

- [ ] The owner says what the open transfer rows in MoneyWiz are
  - **ID**: open-transfer-rows-owner
  - **Tags**: moneywiz, owner, statistics
  - **Details**: Counted 2026-12-22 with `bin/cashcast moneywiz edit --fixes --dry-run`: 28 rows in 6 account
    pairs. In 12 rows MoneyWiz links two unrelated bank rows, each correct on its own. In 10 rows the
    other bank's file covers the date and holds no equal row, so the money went somewhere else. In 3
    rows a join would drop a category. The bank files cannot decide any of them. The agent makes one
    list with the date and account of each row in the private report. The owner names where the money
    went, and the agent applies it.
  - **Blocked**: owner step (only the owner knows where the money went)
  - **Files**: none in the repo
  - **Acceptance**: the statistics check has no open transfer pair, or the owner accepted what is left
  - **Hypothesis**: one list with dates takes the open pairs from 6 to 0 in one sitting
  - **Measurement**: `bin/cashcast weekly --status`, the "Statistics check items" row
  - **Success**: 0 open pairs
  - **Pivot**: if the owner does not remember a row, record it as accepted with today's date
  - **Anchor**: `connectors/playbooks/moneywiz.md`; Nielsen 1994, heuristic 6 (recognition, not recall)

- [ ] `columns` names every file the import can read as recognized
  - **ID**: columns-false-not-recognized
  - **Tags**: engine, import, tests
  - **Details**: Found 2026-12-21 in the weekly. `bin/cashcast columns` prints "not recognized" for bank
    files that the import reads without a problem. It looks for header words only, so it misses files
    that a dedicated reader handles (`find_header` in `engine/src/ledger.rs`, seen on a broker statement).
    Fix: ask the same readers the import uses, in the same order, and print the reader's name.
  - **Files**: `engine/src/ledger.rs`, `engine/src/export.rs`
  - **Acceptance**: a file has the same answer in `columns` and in `import`
  - **Hypothesis**: one shared lookup leaves 0 files that `import` reads and `columns` rejects
  - **Measurement**: a new engine test that runs both on every synthetic fixture format
  - **Success**: 0 disagreements over all fixture formats
  - **Pivot**: if a reader needs the full file to decide, print "read by import, header unknown" instead
  - **Anchor**: Nielsen 1994, heuristic 9 (help users recognize and diagnose errors)

- [ ] The hub hint skips accounts that cannot act as a hub
  - **ID**: hub-hint-only-capable-accounts
  - **Tags**: engine, strategy, tests
  - **Details**: Found 2026-12-21. `engine/src/strategy/interest.rs` proposes the CAD account with the
    highest rate as the transfer hub. It does not check that the account can send the daily moves or
    pay the bills, so it can name a multi-currency wallet or a savings account. Only propose an account
    that the profile lists as a chequing account with a `keep`. For the others, keep only the "move idle
    cash there" half of the sentence.
  - **Files**: `engine/src/strategy/interest.rs`, `engine/tests/app_strategy_sections.rs`
  - **Acceptance**: a wallet or savings account with the best rate is never called a hub
  - **Hypothesis**: one capability check removes every hub hint that the owner cannot follow
  - **Measurement**: a new test with a chequing hub at 1 % and a wallet at 3 %
  - **Success**: the text has no "as the hub" for the wallet, and still has it for a chequing account
  - **Pivot**: if the profile cannot tell the account kinds apart, remove the hub half of the hint
  - **Anchor**: Nielsen 1994, heuristic 2 (match between the system and the real world)

- [ ] A relocation save names a disk error instead of "an update is running"
  - **ID**: relocation-lock-io-error
  - **Tags**: engine, relocation, tests
  - **Details**: Found 2026-12-22 in the review of PR 131. The save waits for its lock in
    `engine/src/relocation/mod.rs` with `try_lock().is_err()`. That treats a real disk error like a
    busy lock, so the user reads "Try again shortly" and it never works. Match `WouldBlock` for the
    wait, and return the lock error at once for `Error`.
  - **Files**: `engine/src/relocation/mod.rs`
  - **Acceptance**: a disk error returns at once with its own message; a busy lock still waits
  - **Hypothesis**: telling the two cases apart gives 0 misleading retry messages
  - **Measurement**: a unit test on the function that maps the two lock errors to a result
  - **Success**: both cases have their own message and the existing lock test still passes
  - **Pivot**: if a disk error cannot be made in a test, test the mapping function alone
  - **Anchor**: Rust `std::fs::TryLockError` docs (https://doc.rust-lang.org/std/fs/enum.TryLockError.html)

- [ ] The engine passes `cargo fmt --check`, and the gate keeps it so
  - **ID**: engine-format-gate
  - **Tags**: engine, ci, hygiene
  - **Details**: Counted 2026-12-22 on 2a38d269: `cargo fmt --check` reports 107 differences in 30 files, and
    `scripts/check.sh` has no format check. An agent that formats one file changes lines it did not
    mean to touch. Format everything in one PR with no other change, on a day with no open engine PR,
    then add the check to the gate.
  - **Files**: `engine/src/`, `engine/tests/`, `scripts/check.sh`
  - **Acceptance**: `cargo fmt --manifest-path engine/Cargo.toml --check` exits 0 in the gate
  - **Hypothesis**: a format gate takes the count from 107 to 0 and keeps it there
  - **Measurement**: `cargo fmt --manifest-path engine/Cargo.toml --check | grep -c '^Diff in'`
  - **Success**: 0, and the gate gets less than 5 seconds slower
  - **Pivot**: if more than 2 open PRs conflict with it, format file by file as each one is changed
  - **Anchor**: Rust Style Guide (https://doc.rust-lang.org/style-guide/)

- [ ] The sync warns when a card's file balance has the wrong sign
  - **ID**: card-sign-auto-check
  - **Tags**: moneywiz, sync, cards, safety
  - **Details**: Found 2026-12-06 by the financial-data-privacy goal judge. A card's
    positive file balance was read as a debt with the wrong sign, and PR 79 added a hand-kept
    list to flip it (`[moneywiz] owed_positive`). On 2026-12-22 the rows proved it was a real
    credit, so the flip itself had made the error. Nothing catches a wrong sign, or a wrong
    entry in the list, until a person compares the card with the live site (skill step 2c). Add a check: a card whose file balance is above zero while its rows
    and MoneyWiz say money is owed gets a warning that names the account and no amount, and
    the transfer plan skips that card until the sign is settled. A listed card whose rows add
    up to a credit gets the same warning.
  - **Files**: `engine/src/inbox.rs`, `engine/src/moneywiz.rs` (balance check), `engine/src/transfers.rs`, a test in `engine/tests/ofx_owed_positive.rs`
  - **Acceptance**: a synthetic QFX with a positive owed card balance and no `owed_positive`
    entry makes `moneywiz sync --dry-run` print the warning (no amount) and the transfer plan
    leave that card out; a listed card prints no warning when its rows say money is owed, and
    prints it when its rows say the bank owes the person
  - **Hypothesis**: a wrong-signed card is caught by the tool on its first sync, not by a
    person days later
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test ofx_owed_positive`
    (new warning and transfer-plan tests); count of wrong-sign warnings in the next 4 weekly runs
  - **Success**: the new tests pass and fail when the check is removed; 0 false warnings in 4 weeklies
  - **Pivot**: if more than 1 false warning in 4 weeklies (a real credit balance), warn only
    when the live or `[moneywiz.balances]` value disagrees in sign
  - **Anchor**: Saltzer and Schroeder 1975 (fail-safe defaults); judge findings, goal session
    2026-12-06

- [ ] net-total has tests for a currency with no rate and for negative or excluded other accounts
  - **ID**: net-total-other-edge-tests
  - **Tags**: net-total, tests
  - **Details**: Found 2026-12-06 by the software-test-rigor goal judge after PR 81. The "Wallets
    and other accounts" Cash line has tests for CAD, USD and a Wise copy, but none for an
    account in a currency with no CAD rate (skipped and listed under "Not counted yet"), a
    negative or zero balance, or an account set to `excluded` or listed in
    `[moneywiz.not_tracked]`.
  - **Files**: `engine/tests/app_strategy_sections.rs`
  - **Acceptance**: 3 new tests: a no-rate account adds nothing and is named in "Not counted
    yet"; a negative balance lowers the line; an excluded account adds nothing
  - **Hypothesis**: each edge already behaves right, and the tests lock it in; any that fails
    is a bug fixed in the same PR
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test app_strategy_sections net_total`
  - **Success**: 3 new tests pass, and each fails when its branch is removed
  - **Pivot**: if an edge fails, fix it first with the test as the failing reproduction
  - **Anchor**: Myers, *The Art of Software Testing* (boundary values, equivalence classes);
    judge findings, goal session 2026-12-06

- [ ] Accounts in rubles and other currencies with no Bank of Canada rate count in the net total
  - **ID**: net-total-no-rate-currencies
  - **Tags**: net-total, fx, owner
  - **Details**: Found 2026-12-06. `net-total` lists accounts in RUB, GEL, MXN and CRC as "Not
    counted yet: no CAD rate". The owner wants the RUB account counted (2026-12-06). The Bank of
    Canada does not publish these series, so a rate needs another source with `source`,
    `as_of`, `review_by` and `confidence` in `knowledge/`, or a rate the owner sets in config.
  - **Files**: `engine/src/live_facts.rs` or `knowledge/data/*.toml`, `engine/src/strategy/net_total.rs`, `engine/tests/net_total.rs`
  - **Acceptance**: with a dated rate for a currency, its accounts count in Cash and leave the
    "Not counted yet" list; with no rate they stay listed
  - **Hypothesis**: a dated, sourced rate per currency lets every held account count, so the
    Cash part covers all accounts the owner marked as counted
  - **Measurement**: `bin/cashcast net-total` "Not counted yet" lines before and after
  - **Success**: 0 "Not counted yet" lines for currencies with a rate; a test per path
  - **Pivot**: if no free dated source exists for a currency, take a rate the owner sets in
    `cashcast.toml` with its date, and warn when it is over 90 days old
  - **Anchor**: owner answer 2026-12-06 (count the RUB account); decision 0015 (live facts)

- [ ] The weekly re-reads live balances after the last MoneyWiz write
  - **ID**: results-page-headline-scope
  - **Tags**: skill, weekly, results-page
  - **Details**: Found by the goal judges on the 2026-12-06 results page. The top line said 8 accounts equal their bank site, but the site reads were 4 hours older than the last MoneyWiz write, and the verdict read as a pass while Wise and 5 investment accounts were not met.
  - **Files**: `.claude/skills/cashcast/SKILL.md` (results page rules), `commands/cashcast-weekly.md`
  - **Acceptance**: the skill orders the live balance read after the last sync or fix write, and the page's top line names the read time and puts any "not met" next to the "yes".
  - **Hypothesis**: with the read after the last write, no judge flags the headline as older than its evidence.
  - **Measurement**: the next session's goal retro (`~/.cache/agentbrew/run-goal/<session>.retro.md`), judge findings by name
  - **Success**: 0 headline-scope findings in the next session
  - **Pivot**: if the owner cannot be present after the sync, label the line "read before the last write" instead
  - **Anchor**: ISA 500 (2009), audit evidence: a conclusion must not go beyond its evidence

- [ ] Every statement a results row cites carries its date
  - **ID**: results-page-statement-dates
  - **Tags**: skill, weekly, results-page
  - **Details**: Found by the goal judges on the 2026-12-06 results page. The E*TRADE row said MoneyWiz cash equals the statement, but named no statement date; the latest statement was 5 weeks old.
  - **Files**: `.claude/skills/cashcast/SKILL.md` (results page rules), `commands/cashcast-weekly.md`
  - **Acceptance**: the skill says each row that cites a statement names its closing date and says it is not a live check.
  - **Hypothesis**: dated statement rows remove the judges' statement-date finding.
  - **Measurement**: the next session's goal retro (`~/.cache/agentbrew/run-goal/<session>.retro.md`), judge findings by name
  - **Success**: 0 statement-date findings
  - **Pivot**: if statements lack a parsed date, add the closing date to `moneywiz diagnose` output
  - **Anchor**: ISA 500 (2009): evidence is dated

- [ ] Backtest numbers keep the backtest's own labels
  - **ID**: results-page-backtest-labels
  - **Tags**: skill, weekly, results-page
  - **Details**: Found by the goal judges on the 2026-12-06 results page. The page called the backtest's "Month end (cumulative net)" miss month-end cash. The spending conclusion cited no backtest sign (cause tracked in `forecast-spending-double-count`).
  - **Files**: `.claude/skills/cashcast/SKILL.md` (results page rules), `commands/cashcast-weekly.md`
  - **Acceptance**: the skill says to copy each backtest line's label word for word and to cite the line for any direction claim.
  - **Hypothesis**: word-for-word labels remove the label finding.
  - **Measurement**: the next session's goal retro (`~/.cache/agentbrew/run-goal/<session>.retro.md`), judge findings by name
  - **Success**: 0 backtest-label findings
  - **Pivot**: if labels stay unclear to readers, rename the backtest output lines in `engine/src/forecast/`
  - **Anchor**: Hyndman and Athanasopoulos (2021), Forecasting: Principles and Practice, ch. 5: name the accuracy measure

- [ ] Each results figure names the saved file it comes from
  - **ID**: results-page-figure-sources
  - **Tags**: skill, weekly, results-page
  - **Details**: Found by the goal judges on the 2026-12-06 results page. Casa's newest-row date named no file, and judges could not trace some figures (they grepped without thousands commas).
  - **Files**: `.claude/skills/cashcast/SKILL.md` (results page rules), `commands/cashcast-weekly.md`
  - **Acceptance**: the skill says each table names its source file in a visible line, and each figure appears in that file in the same form (commas included).
  - **Hypothesis**: with sources named in the same form, no judge reports an untraceable figure.
  - **Measurement**: the next session's goal retro (`~/.cache/agentbrew/run-goal/<session>.retro.md`), judge findings by name
  - **Success**: 0 untraceable-figure findings
  - **Pivot**: if figures still fail to trace, generate the page from a script that reads the saved files
  - **Anchor**: Few (2013), Information Dashboard Design: every figure from a declared source

- [ ] The sync summary shows each account's last data day
  - **ID**: results-page-data-through
  - **Tags**: skill, weekly, results-page
  - **Details**: Found by the goal judges on the 2026-12-06 results page. "Last day off: none" for 19 accounts reads as "all current", though some accounts' data ended weeks or months earlier.
  - **Files**: `.claude/skills/cashcast/SKILL.md` (results page rules), `commands/cashcast-weekly.md`
  - **Acceptance**: the page's sync table has a "data through" column next to "Last day off".
  - **Hypothesis**: a data-through column removes the over-read finding.
  - **Measurement**: the next session's goal retro (`~/.cache/agentbrew/run-goal/<session>.retro.md`), judge findings by name
  - **Success**: 0 last-day-off over-read findings
  - **Pivot**: if the column is noisy, show only accounts with data older than 7 days
  - **Anchor**: ISA 500 (2009): state what a check covers

- [ ] The strategy's Chexy line compares a paid plan with the standard fee
  - **ID**: strategy-chexy-plan-vs-standard
  - **Tags**: strategy, cards, rent
  - **Details**: Found 2026-11-29. `strategy` says a paid Chexy plan "saves $0.00 in fees", so
    the whole membership counts as a loss. It computes the rent fee at the plan's own rate on
    both sides. The right comparison is the standard rate against the plan rate on a year of
    rent. Read the standard rate from `knowledge/data/` with a source, and test with synthetic
    rent. Update 2026-11-30: when the profile sets `[goals] credit_builder = true`, the line
    names the plan's credit reporting as the reason to keep it, and never advises dropping it
    on fees alone.
  - **Hypothesis**: the stated yearly loss of a paid Chexy plan moves from the membership fee
    (wrong) to fee − (standard − plan rate) × rent, within $1 of a hand calculation.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml chexy_plan` with a synthetic
    profile (rent 3,000 a month, plan 1.5% at $150).
  - **Success**: the line reads a loss of $90.00 (150 − 0.25% × 36,000) for that profile.
  - **Pivot**: if the standard rate is not a sourced fact, print both rates and no verdict.
  - **Anchor**: Basili, Caldiera, Rombach 1994 (GQM).

- [ ] A check after MoneyWiz's quote refresh flags holdings it renamed or re-priced
  - **ID**: moneywiz-post-refresh-check
  - **Tags**: moneywiz, investments, prices
  - **Details**: Found 2026-11-30. After `edit --fixes` renamed two crypto holdings to their
    listing (`BTC-CAD`, `TON (no quote)`), they were back to the bare symbols within 35 minutes,
    and no cashcast process wrote in between. A second write held. The cause is unknown. Add a
    read-only check (in `moneywiz diagnose`) that compares each holding's name and price with
    the last plan `edit --fixes` applied, and names each one MoneyWiz changed, with the time.
  - **Files**: `engine/src/moneywiz_networth.rs`, `engine/src/moneywiz_edit.rs`,
    `engine/tests/moneywiz_edit.rs`
  - **Hypothesis**: holdings that drift after a write without notice fall from 2 (2026-11-30)
    to 0, because the check names each one at the next diagnose.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test moneywiz_edit
    refresh_drift` with a synthetic store whose holding name changed after the plan.
  - **Success**: the test passes, and on the owner's data a diagnose 1 hour after a write
    lists 0 unexplained renames.
  - **Pivot**: if MoneyWiz renames holdings every refresh, stop renaming and set
    `[moneywiz.prices]` for those holdings instead.
  - **Anchor**: Kleppmann 2017, *Designing Data-Intensive Applications*, ch. 7 (detect lost
    updates).

- [ ] `sync status` clears a failed Reminders run once `reminders sync` succeeds
  - **ID**: sync-status-after-reminders-sync
  - **Tags**: tasks, reminders, sync
  - **Details**: Found 2026-11-22. Reminders sync failed on missing access; the owner granted it,
    and a rerun of `bin/cashcast reminders sync` worked. `bin/cashcast sync status` still said
    "reminders: last run failed … no full Reminders access". Only `sync all` writes
    `data/sync-state.json` (`engine/src/tasks/sync.rs` `save_state`), so a standalone target run
    that succeeds never replaces the old failure.
  - **Files**: `engine/src/tasks/sync.rs`, `engine/src/tasks/apple.rs`, `engine/src/core/cli.rs`
  - **Acceptance**: a failing synthetic test: a failed state, then a good `reminders sync` with the
    fake JXA, then `sync status` reads "in sync"; then the fix.
  - **Hypothesis**: stale "last run failed" lines after a good standalone run fall from 1 of 1 to 0.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test app_tasks` (the new test)
    and `bin/cashcast sync status` after `bin/cashcast reminders sync`
  - **Success**: the test passes and `sync status` shows no stale failure after a good run
  - **Pivot**: if a standalone run must not touch the shared state, print "rerun `sync all`" in
    the failed line instead
  - **Anchor**: Nygard 2018, *Release It!* 2nd ed. (health checks must reflect the latest result)

- [ ] `bin/cashcast` in a worktree finds the main checkout's private data or says where it is
  - **ID**: worktree-finds-private-data
  - **Tags**: launcher, agent, worktree
  - **Details**: Found 2026-11-22. In an agent worktree (`.claude/worktrees/<name>`) every command
    failed "no profile for user 'default'. Run: bin/cashcast users adopt", because `private/` lives
    only in the main checkout. The hint sends a person to adopt a new user, which is wrong there.
    `CASHCAST_ROOT=<main checkout>` did not help for `tasks` and `sync status`.
  - **Files**: `bin/cashcast` (release branch owns it: coordinate), `engine/src/core/users.rs`,
    `tests/repo/launcher.sh`
  - **Acceptance**: a repo test runs the launcher from a fake worktree with no `private/` and gets
    either the main checkout's data or a hint naming the main checkout path, never "users adopt".
  - **Hypothesis**: worktree runs that print the "users adopt" hint fall from 100 % to 0 %.
  - **Measurement**: `tests/repo/run.sh launcher`
  - **Success**: the new case passes; no "users adopt" hint in a worktree
  - **Pivot**: if reading the main checkout's data from a worktree breaks the privacy rules, print
    only the main checkout path and stop
  - **Anchor**: Nielsen 1994, *Usability Engineering* (error messages that help recover)

- [ ] Land or close the first 10 Dependabot pull requests
  - **ID**: dependabot-first-batch
  - **Tags**: deps, security, ci
  - **Details**: Found 2026-11-22. `.github/dependabot.yml` (added in #5) opened 10 PRs at once: #9-#13
    bump engine crates (serde_json, aes-gcm, getrandom, calamine, rusqlite) and #14-#18 bump web dev
    tools (vitest, vite, typescript, biome, plugin-react). Several are major versions (vitest 2 to 4,
    vite 5 to 6, typescript 5 to 7, biome 1 to 2, rusqlite 0.40 to 0.43), so they may need code
    changes, and each runs `gate`. Merge the patch and minor ones whose CI is
    green; for each major one, either fix what breaks in the same PR or close it with the reason and
    an `ignore` rule for that major version. Keep the `limit 5` per ecosystem.
    Checked 2026-12-21: all 47 open security alerts (8 critical) are in web development tools
    (vite, vitest, tinypool, esbuild), none in the engine. Land #97 (vite) and #14 (vitest) first.
  - **Hypothesis**: open Dependabot PRs drop from 10 to 0 within one session, and later weekly
    batches stay at 3 or fewer open, because each one is merged or closed with a reason.
  - **Measurement**: `gh pr list --repo fyodoriv/cashcast --author app/dependabot --state open --json number --jq length`.
  - **Success**: 0 open from this batch, every merged one with a green `gate`.
  - **Pivot**: if more than 3 major bumps each need over an hour of fixes, group the web dev tools
    into one Dependabot group and do them as one planned upgrade task instead.
  - **Anchor**: GitHub Dependabot version updates docs (https://docs.github.com/en/code-security/dependabot);
    Forsgren, Humble, Kim 2018 (deployment frequency).

- [ ] Find the flat cash gap in two MoneyWiz investment accounts
  - **ID**: moneywiz-invest-cash-gap
  - **Tags**: moneywiz, investments
  - **Details**: Found 2026-11-22 after the weekly `edit --fixes`. Units match the broker in both
    accounts, but `moneywiz diagnose` "Gap by month" shows a flat cash gap: SunLife RRSP since
    2025-11 and Non-registered simple since its first buy (its opening-balance fix was skipped
    because another fix already sets it). A flat gap is a wrong start, not a missing row.
  - **Files**: `engine/src/moneywiz_invest.rs`, `engine/src/moneywiz_edit.rs`, `engine/tests/moneywiz_edit.rs`
  - **Acceptance**: a failing synthetic test where two fixes touch one opening balance, then the fix.
  - **Hypothesis**: `moneywiz diagnose` "Last day off: none" goes from 17 of 19 accounts to 19 of 19.
  - **Measurement**: `bin/cashcast moneywiz diagnose` (count of "Last day off" cells reading none)
  - **Success**: 19 of 19 after one weekly `edit --fixes`
  - **Pivot**: if the gap is a cash leg the broker file lacks, report it as a hand entry and stop
  - **Anchor**: Fellegi & Sunter 1969, *JASA* 64(328) (record linkage with match weights)

- [ ] The weekly keeps the bank balances it reads until `weekly --balance` runs
  - **ID**: weekly-balances-survive-long-run
  - **Tags**: weekly, transfers, agent
  - **Details**: Found 2026-11-22 in the attended Sunday run. Step 1c reads each balance in the
    browser, but step 2 runs after every download (about 2 hours later). The agent's context was
    compacted in between and the balances were gone, so `weekly` ran without `--balance` and made
    no transfer plan. Options: run `bin/cashcast transfers --balance …` right after the last
    balance read and keep only its output; or a `balances record ID=AMOUNT` command that saves
    them to the user's private data for that day, which `weekly` reads.
  - **Files**: `.claude/skills/cashcast/SKILL.md` (weekly steps 1c and 2), `skills/bank-balances/SKILL.md`, maybe `engine/src/transfers.rs`
  - **Acceptance**: the Sunday run makes a transfer plan with every balance read that day, even
    after a context compaction; no balance enters a file outside `private/`.
  - **Hypothesis**: Sunday runs that read balances but end with no transfer plan fall from 1 of 1
    (2026-11-22) to 0 of the next 4.
  - **Measurement**: the "Transfers" section of `private/.../out/weekly.html` each Sunday (`bin/cashcast weekly` prints it)
  - **Success**: 4 of 4 Sundays with balances read also show a transfer plan
  - **Pivot**: if a stored balance goes stale in use, drop storage and run `transfers` per bank right after each read
  - **Anchor**: Gray & Reuter 1993, *Transaction Processing*, ch. 1 (durable state across a long-running activity)

- [ ] `fetch collect` unpacks a Kraken ledgers ZIP and Kraken prices have one command
  - **ID**: kraken-zip-and-prices
  - **Tags**: fetch, kraken, crypto
  - **Details**: Found 2026-11-22. (1) Kraken's export is a ZIP; `fetch collect` moves only plain
    files, so the agent unzips by hand (playbook step 6) and old ZIPs pile up in Downloads.
    (2) The price top-up has no cashcast command: agents hand-write a script into the user's
    prices folder each week, and its ETHW pairs fail (ETHWEUR and ETHWUSD are not valid Kraken pairs).
  - **Files**: the `fetch collect` code in `engine/src/` (`rg -n "fn collect" engine/src`), `engine/src/api.rs` (Kraken public ticker), `connectors/playbooks/kraken.md`
  - **Acceptance**: a synthetic ZIP with a ledgers CSV and a canary lands in the inbox as the CSV, the ZIP is parked; `bin/cashcast api prices kraken` saves today's prices for every held asset with a valid pair and names the assets it skipped.
  - **Hypothesis**: hand steps per Sunday for Kraken fall from 2 (unzip, price script) to 0.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test fetch` plus the weekly gap log
  - **Success**: 0 hand steps for Kraken on the next Sunday run
  - **Pivot**: if Kraken's public ticker lacks a held asset, read its price from the ledger's last trade instead
  - **Anchor**: Hunt & Thomas 1999, *The Pragmatic Programmer*, tip 61 ("Don't use manual procedures")

- [ ] The sync worktree has one documented command to run the engine on the owner's data
  - **ID**: sync-worktree-runner
  - **Tags**: weekly, moneywiz, agent
  - **Details**: Found 2026-11-22. The skill says to use `~/.local/state/cashcast/sync` when the
    checkout is not clean `main`, but names no command; each run writes its own wrapper
    (`CASHCAST_ROOT=$HOME/apps/cashcast <sync>/engine/target/release/cashcast-engine cli …`). The
    scheduled run on 2026-11-22 ran some commands with the main checkout's engine (a feature
    branch with uncommitted edits) instead.
  - **Files**: `.claude/skills/cashcast/SKILL.md` step 0 (release-owned), `connectors/playbooks/moneywiz.md`, maybe a `scripts/sync-run.sh`
  - **Acceptance**: the skill names one command; a test runs it on the parity fixture and checks it used the sync worktree's binary.
  - **Hypothesis**: weekly commands run with an engine other than the sync worktree's fall from some (2026-11-22) to 0.
  - **Measurement**: the run transcript's engine paths (`rg -c "apps/cashcast/engine/target" <transcript>`) on the next two Sundays
  - **Success**: 0 commands on the main checkout's engine while it is not clean `main`
  - **Pivot**: if a wrapper still drifts, make `bin/cashcast` itself refuse a dirty or non-main checkout for `weekly`
  - **Anchor**: Humble & Farley 2010, *Continuous Delivery*, ch. 5 (one artifact, built once, run everywhere)

- [ ] The scheduled Sunday run reaches the owner when Remote Control is off
  - **ID**: sunday-run-start-push
  - **Tags**: weekly, scheduled
  - **Details**: Found 2026-11-22. The scheduled run waited 30 minutes for 1Password ("This tool
    requires an attended session"), but its start push never reached the phone because Remote
    Control was inactive. Also add the Chrome check (`tabs_context_mcp`) to the start push, so
    the owner connects Chrome before opening the run.
  - **Files**: `~/.claude/scheduled-tasks/cashcast-moneywiz-weekly-sync/SKILL.md`, `.claude/skills/cashcast/SKILL.md` weekly step 1
  - **Acceptance**: the start push reaches the owner on a Sunday with Remote Control off (macOS notification or a Reminders item due now).
  - **Hypothesis**: Sunday runs whose bank sign-ins time out unattended fall from 1 of 1 to 0 of the next 4.
  - **Measurement**: `mcp__scheduled-tasks__list_task_runs` for `cashcast-moneywiz-weekly-sync`, plus the run's "blocked" list
  - **Success**: 0 of 4 runs list the browser banks as blocked for want of an attended session
  - **Pivot**: if no channel reaches the owner, move the run to a time the owner sits at the Mac
  - **Anchor**: Forsgren, Humble & Kim 2018, *Accelerate*, ch. 13 (monitoring and alerting that reaches a person)

- [ ] PayPal sign-in works with the account's passkey
  - **ID**: paypal-passkey-signin
  - **Tags**: fetch, paypal, owner
  - **Details**: Found 2026-11-22. PayPal now asks for Face ID or Touch ID; "Try another way"
    did nothing and the page hung, so the PayPal export was skipped. The owner needs to be at the
    Mac to answer the passkey prompt, or to turn on password sign-in for PayPal.
  - **Files**: `connectors/playbooks/paypal.md`
  - **Acceptance**: the playbook says what to do at the passkey prompt; the next Sunday run gets a PayPal CSV.
  - **Hypothesis**: Sunday runs with no PayPal export fall from 1 of 1 to 0 of the next 4.
  - **Measurement**: `bin/cashcast fetch plan --all` (PayPal's last download date) each Sunday
  - **Success**: a PayPal file under 8 days old on 4 of 4 Sundays
  - **Pivot**: if a passkey always needs the owner, move PayPal to a monthly owner step
  - **Anchor**: W3C 2021, *Web Authentication Level 2* (user-presence step a script cannot complete)

- [ ] `sync all` restarts a hung Calendar or Reminders and retries once
  - **ID**: sync-restart-hung-app
  - **Tags**: sync, apple, weekly, unattended
  - **Details**: On 2026-11-16 Calendar did not answer `sync all` twice (the morning sync and
    the weekly run's last step): "Calendar is not responding (no answer in 90 s)". After
    `killall Calendar` and `open -g -a Calendar` the same sync finished in 10 s. The Sunday run
    is unattended, so the engine should do this itself: on a timeout, quit the app, reopen it in
    the background, and run the script once more before it reports the step as stopped. Until
    then, the skill's weekly step 4 does it by hand.
  - **Files**: `engine/src/tasks/apple.rs` (`run_jxa`, `TIMEOUT`), `tests/fakes/` (a fake
    osascript that hangs once), `engine/tests/` (a sync test)
  - **Acceptance**: a failing test first (the fake hangs on the first call: the sync must
    restart and pass on the second); then a weekly run shows no stopped `sync all` step.
  - **Hypothesis**: weekly runs whose `sync all` step stops fall from 2 of 2 (2026-11-16) to 0
    of the next 4 Sundays.
  - **Measurement**: `rg -c '"event":"weekly"' .metrics/events.jsonl` with the sync step result, or the
    weekly page's "Steps that stopped" each Sunday
  - **Success**: 0 stopped sync steps in 4 Sunday runs
  - **Pivot**: if a restarted app still hangs, the cause is the script, not the app: profile the
    JXA calls (event count per call) instead of adding more retries
  - **Anchor**: Nygard 2018, *Release It!* 2nd ed., ch. 5 (timeouts and fail-fast with
    bounded retries)

- [ ] Old worktrees and merged branches are cleaned up
  - **ID**: worktree-cleanup
  - **Tags**: git, hygiene, owner
  - **Details**: On 2026-11-06 an agent removed 18 worktrees that were clean and merged (32 → 14 left, plus
    agent worktrees of the running session). What is left needs the owner: unmerged work, uncommitted files,
    or a running session. The owner decides per worktree; the agent never force-removes these.
    - `~/apps/cashcast-live` (detached, clean, merged): the owner's live checkout? Keep or remove.
    - `.claude/worktrees/cards-now` (`feat/cards-now`, squash-merged, 1 uncommitted file): look, then remove.
    - `.claude/worktrees/agent-a1895…`, `agent-a9c0…`, `agent-af15…` (`worktree-agent-*`, unmerged, clean),
      `optimistic-golick-807471` (detached, unmerged): read `git log origin/main..HEAD`, keep or remove.
    - `agent-a2501…` (`feat/rust-11-python-free`), `agent-a8bf…` (`feat/rust-9-sync-all`), `agent-ae0b…`
      (`feat/rust-10-no-fallback`), `distracted-tesla-7501c5` (`feat/unexpected-charges`): merged, but a
      process still runs in them. Remove after those sessions end.
    A hook blocks force-deleting local branches: the owner runs `git branch -D` for merged branches,
    including `fix/ledger-dedupe-exports` (PR #94).
  - **Blocked**: owner step (decisions on unmerged work; sessions still running).
  - **Files**: none in the repo (git metadata only)
  - **Acceptance**: `git worktree list` shows only worktrees with open PRs, unmerged work, or running sessions.
  - **Hypothesis**: worktrees drop from 26 to 8 or fewer, so old checkouts stop holding stale engine builds
    and branch views stay short.
  - **Measurement**: `git worktree list | wc -l`
  - **Success**: 8 or fewer
  - **Pivot**: if more than half hold unmerged work, stop and ask the owner which to keep
  - **Anchor**: Forsgren, Humble, Kim 2018 (DORA: small batches, short-lived branches)

- [ ] Add the 2027 tax year when the CRA publishes indexation
  - **ID**: tax-2027
  - **Tags**: knowledge, tax
  - **Details**: Copy `knowledge/data/tax_ca_2026.toml` to `tax_ca_2027.toml` with the new brackets, BPA, CPP/EI
    and TFSA/RRSP limits from canada.ca, and point `engine/src/strategy/tax.rs` at the file for the current year.
  - **Files**: `knowledge/data/`, `engine/src/strategy/tax.rs`
  - **Acceptance**: `bin/cashcast knowledge check` shows 0 problems; the tax tests pass for all 13 jurisdictions.
  - **Hypothesis**: Updating within a month of the CRA release keeps marginal-rate errors under 0.5 points.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test app_strategy_math tax` plus a spot check of 3 provinces against the CRA page
  - **Success**: all 13 jurisdictions within 0.5 points of the CRA rates at 3 income levels
  - **Pivot**: a provincial rule the model cannot express (a new surtax shape) → model it, or mark that province "estimate"
  - **Blocked**: checked 2026-11-01: the CRA has not published the 2027 indexation yet (the canada.ca
    indexation page still ends at 2026, 2.0 %; usually mid to late November). Look again 2026-11-20.
  - **Anchor**: CRA "Canadian income tax rates for individuals" (yearly release)

- [ ] `cards now` reads the same fresh rows as `cards missed`
  - **ID**: cards-now-fresh-rows
  - **Tags**: cards, bug, moneywiz
  - **Details**: Found 2026-11-22 in the Sunday weekly. `cards now` counts caps and rent from the
    forecast import, which can end weeks before today and uses export account names. `cards
    missed` now reads MoneyWiz rows mapped through `[moneywiz.accounts]` (engine/src/main.rs
    `cards`), so the two can disagree on this month's spend toward a cap.
  - **Files**: `engine/src/main.rs` (`cards`), `engine/src/cards.rs` (`now`, `moneywiz_rows`), `engine/tests/cards.rs`
  - **Acceptance**: a failing synthetic test first: import rows that end before this month,
    MoneyWiz rows inside it; `cards now` counts the MoneyWiz rows toward the cap.
  - **Hypothesis**: weeks where `cards now` reports 0 spend this month while MoneyWiz holds card
    rows fall from 1 (2026-11-22) to 0.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test cards`
  - **Success**: the new test passes and the next weekly's `cards now` cap spend is above 0
  - **Pivot**: if MoneyWiz rows lack the reward category the cap needs, map categories with
    `knowledge/data/merchants.toml` instead of switching the source
  - **Anchor**: Kimball & Ross 2013, *The Data Warehouse Toolkit*, ch. 1 (one conformed source per fact)

- [ ] The nomads collector keeps a transit gap as one absence and warns on border days
  - **ID**: citizenship-nomads-border-days
  - **Tags**: paperwork, citizenship, quality
  - **Details**: Found 2026-11-23 in the travel check. (1) `collect nomads` turned a gap of
    2 days between two stays abroad (a long flight with a stop) into "returned to Canada, then
    left again": two trips with a visit to Canada that never happened. (2) The list holds
    arrival days: a trip whose first stay starts the day after an evening flight got a leave day
    1 day late. (3) `citizenship answers` gives no hint that a trip's border days are unchecked.
  - **Files**: `engine/src/paperwork/citizenship/collect.rs`, `engine/src/paperwork/citizenship/answers.rs`,
    `engine/tests/citizenship.rs`, `skills/citizenship-application/SKILL.md`
  - **Acceptance**: a failing synthetic test first for each: (1) a gap of up to 2 days between
    two stays abroad, with no stay in Canada, stays one absence; (2) `answers` prints one WARN
    that names how many trips have border days from the nomads list only, until `put` sets them.
  - **Hypothesis**: border days that are wrong by 1 day or a false visit to Canada reach the
    owner's review 0 times without a warning (2 of 5 trips and 1 gap did on 2026-11-23).
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test citizenship`
  - **Success**: the 2 new tests pass and parity shows 0 mismatches
  - **Pivot**: if a gap cannot be told from a real short visit without more data, keep the
    two trips and only print the warning
  - **Anchor**: Beizer 1990, *Software Testing Techniques* (a regression test per defect)

- [ ] The citizenship judge knows the official document checklist and its version
  - **ID**: citizenship-checklist-fact
  - **Tags**: paperwork, citizenship, knowledge
  - **Details**: On 2026-11-22 the upload list was checked by hand against IRCC form CIT 0007
    (version 10-2026). Three rules were not in the skill's upload step: the identity page of
    every passport that covers the 5-year period (and any extension stamp page); two IDs with
    both sides when both hold information, where a passport page can be one of them; the same
    application date in the presence calculation and on the form. A new form version would go
    unnoticed. Store the checklist as a sourced fact with `as_of` and `review_by`, list its
    items in the skill's upload step, and let `citizenship answers` warn when the fact is past
    its review date.
  - **Files**: `engine/src/paperwork/facts.rs`, `engine/src/paperwork/citizenship/answers.rs`,
    `engine/tests/citizenship.rs`, `skills/citizenship-application/SKILL.md`
  - **Acceptance**: a synthetic test where the fact is past `review_by` makes the judge print a
    warning line; the skill's upload step lists the three rules with the source link.
  - **Hypothesis**: upload items found only by a hand check fall from 3 to 0 in the next
    application run, because the skill lists the checklist items.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test citizenship`, and a
    count of upload items a session has to add by hand in the next guided run
  - **Success**: the new test passes and the next run adds 0 items by hand
  - **Pivot**: if IRCC's online upload list differs from CIT 0007 in 2 or more items, source the
    fact from the online application's own list instead
  - **Anchor**: Gawande 2009, *The Checklist Manifesto*; IRCC form CIT 0007 (10-2026)

- [ ] `jobs compare` pairs a person's own pay rows by company without naming it
  - **ID**: jobs-compare-pair-own-rows
  - **Tags**: jobs, privacy, engine
  - **Details**: Found 2026-12-21. A private pay row (careerbrew `jobs/market.yaml`) shows as
    `(your row yours-2)` and is never paired with the same company in the home city, because a
    company name can be the person's employer. So pay that counts stock, which people can only
    save as private rows, gives no same-company answer. Pair two private rows whose `company`
    matches and print only their numbers: `yours-2 against yours-9, same company`. The `basis`
    of both rows must match too, so salary is never compared with total pay.
  - **Files**: `engine/src/jobs.rs`, `engine/tests/jobs.rs`, `skills/job-compare/SKILL.md`
  - **Acceptance**: two private rows of one company give one difference line; no company, note or
    source is printed; a private row is still never paired with a public one
  - **Hypothesis**: pairing by a hidden name answers the with-stock question inside the app, so no
    side script is needed
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test jobs own_rows_pair`
    with a canary company name
  - **Success**: the test finds 1 pair and 0 canaries, and fails when the pairing is removed
  - **Pivot**: if a pair of row numbers can still reveal the company, print only the median of
    all pairs
  - **Anchor**: `docs/user-stories.md` US-43; Card and Krueger 1994 (matched comparison)

- [ ] `[job].pay` accepts only a TOML number
  - **ID**: job-pay-strict-number
  - **Tags**: jobs, engine
  - **Details**: Found 2026-12-21 by the review of #120. `py::num` reads `pay = true` as 1 and
    `pay = "250000"` as a number, but the error text says "must be a number". Refuse both.
  - **Files**: `engine/src/jobs.rs`, `engine/tests/jobs.rs`
  - **Acceptance**: `true` and `"250000"` give the `pay` error; `250000` and `250000.0` work
  - **Hypothesis**: a strict type check removes the last way a typing slip changes the tax without
    a word
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test jobs a_job_pay`
  - **Success**: both new cases fail before the change and pass after it
  - **Pivot**: if other profile keys accept text numbers on purpose, keep this and fix the wording
  - **Anchor**: Saltzer and Schroeder 1975 (fail-safe defaults)

- [ ] The job report says why careerbrew failed
  - **ID**: jobs-careerbrew-reason
  - **Tags**: jobs, engine
  - **Details**: Found 2026-12-22. When careerbrew stops, the report says only `careerbrew failed
    (exit 2)`. The real cause was a package cache the sandbox could not write, and it took a second
    run by hand to see it. Add the last line careerbrew printed to its error stream, cut to 200
    characters. Never print its normal output: that can hold private rows.
  - **Files**: `engine/src/careerbrew.rs`, `engine/tests/jobs.rs`
  - **Acceptance**: a fake careerbrew that prints a reason and exits 2 shows that reason; a canary
    on its normal output never shows
  - **Hypothesis**: the reason in the message removes the second run by hand
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test jobs careerbrew_reason`
  - **Success**: the test fails before the change and passes after it
  - **Pivot**: if the error stream can hold private text, print a fixed hint for each exit code
  - **Anchor**: Nielsen 1994, heuristic 9 (help users recognize, diagnose and recover from errors)

## P3

- [ ] Update vite and vitest to versions with no open security alert
  - **ID**: web-dev-tools-alerts
  - **Tags**: web, security, tooling
  - **Details**: GitHub lists 47 open alerts (8 critical, 2 high) on 2026-12-23. All are development tools of `web/` (vite, vitest, tinypool, @vitest/mocker, esbuild); none ships in the app. Update them together, keep Node and the build output working.
  - **Files**: `web/package.json`, `web/pnpm-lock.yaml`
  - **Acceptance**: web tests, build and the browser tests pass; no open alert for these packages
  - **Hypothesis**: one update of the two direct packages closes all alerts
  - **Measurement**: `gh api --method GET repos/fyodoriv/cashcast/dependabot/alerts -f state=open -F per_page=100 --jq length`
  - **Success**: 0 open alerts
  - **Pivot**: if a major version breaks the build, take the newest patched minor version instead
  - **Anchor**: OWASP Top 10 2021, A06 "Vulnerable and Outdated Components"

- [ ] Recording goldens in a fresh worktree keeps out the build line
  - **ID**: parity-record-builds-web
  - **Tags**: tests, tooling
  - **Details**: `scripts/rust-parity.sh --record` in a fresh worktree records the one-time line "Building the web app" in `128-start.out`, and the
    next compare fails. Build `web/dist` first, or refuse a golden with that line
  - **Files**: `scripts/rust-parity.sh`
  - **Acceptance**: a record in a fresh worktree changes no golden by that line
  - **Hypothesis**: building first removes a false difference
  - **Measurement**: record then compare in a fresh worktree
  - **Success**: 0 differences
  - **Pivot**: if the build is too slow, refuse with the command to run
  - **Anchor**: seen twice on 2026-12-23 (PRs 156 and 157)

- [ ] Raise the sanitized investment proposal from 6/6/6 to 8 each with the open reviewer notes
  - **ID**: invest-proposal-judge-notes
  - **Tags**: invest, strategy, review
  - **Details**: Found 2026-12-20. Three judge rounds scored the sanitized proposal 5/6/5,
    6/6/6 and 6/6/6 of 10: a plateau, so there is no fourth round yet. The quick text fixes
    are in the proposal. These notes are open:
    L1 show that the bank-to-bank move cuts net cost, with the fee facts per bank;
    L3 check pending debits and autopays at both banks before the move date;
    L5 name the move date and its settlement before the card payment;
    L8 settle whether TFSA assets count toward layer 3 and also in the investments total;
    A1 write what happens if the owner says no to the crypto interim risk;
    A2 show how layer 1 reaches 100% (pay is the only source) and by when, as a range;
    A3 add the crypto share of total investments next to the share of priced holdings;
    A4 say what happens if the unclassified share stays above half after the market-data run;
    A5 add a full-portfolio downside, not only priced holdings;
    T2 name the source and read date of the RRSP room (latest notice of assessment plus
    this year's earned income);
    T3 name the bracket threshold behind the 43/57 split and its knowledge fact id.
  - **Files**: `~/.local/state/cashcast/reports/invest-proposal-1220-sanitized.md` (private
    report folder), `private/profile.toml` (`[investment_strategy]`),
    `skills/money-strategy/references/investment-plan.md`
  - **Acceptance**: three independent reviewers each score the sanitized proposal 8 or more
    of 10, with no amounts or names in it
  - **Hypothesis**: closing the eleven open notes lifts each reviewer's score by 2 points
    because each note names a gap a reader could not rebuild from the text alone
  - **Measurement**: three reviewer scores of 10 on the sanitized proposal (the judge
    prompt in `/tmp/claude/workers/judge-round3.md`); 6/6/6 on 2026-12-20
  - **Success**: every score at 8 or more, or three scores averaging 8
  - **Pivot**: if two rounds in a row stay under 7 each, stop adding text and cut the
    proposal to the decision, the ladder and the dated calendar only
  - **Anchor**: three judge rounds on 2026-12-20 (5/6/5, 6/6/6, 6/6/6); owner rule that each
    dated decision carries an action, a reason and a Plan B (AGENTS.md "Investment review")

- [ ] Let the action catalog hold web-only actions, and retire 3 CLI verbs that only mirror web views
  - **ID**: cli-web-first-catalog
  - **Tags**: cli, actions, web
  - **Details**: owner rule 2026-12-02: the web app and agents come first; a CLI verb stays only when it helps (an agent, script or schedule runs it, or the work is terminal-only). Two findings from an audit of `bin/cashcast actions --json` (50 verbs, callers found with `rg` across scripts, skills, LaunchAgents and code; tests and docs left out). (1) `totals`, `budget` and `alternatives` have web views and no caller. (2) The catalog follows the parser (`engine/src/core/commands.rs`), and AGENTS.md routes every new action through "Add a CLI command", so a web-only feature can reach agents only by adding a CLI verb. Let the catalog list web-only actions (name, arguments, the web route an agent calls), then drop the 3 verbs (the AGENTS.md row already says a CLI command is added only when it helps) (keep their web routes; update the parity goldens).
  - **Hypothesis**: new web features add 0 parity-only CLI verbs, and the catalog loses 3 dead verbs with 0 lost web paths.
  - **Measurement**: `bin/cashcast actions --json | jq length` before and after; a test that adds a web-only action and finds it in the catalog with no parser entry; `scripts/rust-parity.sh` 0 mismatches.
  - **Success**: the test passes, 3 verbs removed, gate green.
  - **Pivot**: the Rust web handlers need the parser's argument checks → keep the parser as the catalog and mark such verbs agent-only, hidden from the CLI help.
  - **Anchor**: Hunt and Thomas 1999, DRY (one source of truth for each piece of knowledge).

- [ ] `moneywiz income` lists salary deposits by date and account
  - **ID**: income-deposits-by-date
  - **Tags**: moneywiz, income
  - **Details**: Found 2026-11-30 (income question goal). `moneywiz income` gives month totals
    only, so pay cheques that moved to a new account could be matched to pay dates only by month
    arithmetic. Add a table of each salary-sized deposit's date and account (no amounts beyond
    the existing totals' rounding, no payees), set against the `[pay]` schedule, so each pay
    date shows "found in <account>" or "missing".
  - **Files**: `engine/src/moneywiz_income.rs`, `engine/tests/moneywiz_income.rs`
  - **Acceptance**: a synthetic test where 2 of 26 pay dates land in a second account; the
    table lists all 26 dates as found and names the second account.
  - **Hypothesis**: pay dates an agent must match by hand fall from 26 per year to 0.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test moneywiz_income`, plus
    one real run that lists every pay date of the last 12 months
  - **Success**: 26 of 26 pay dates show an account on the owner's data
  - **Pivot**: if a date-level table leaks too much detail for `agent:aggregates`, show only the
    count of pay dates found per account per month
  - **Anchor**: ISA 505 (external confirmations: trace each item, not only the total)

- [ ] Citizenship test view: judge follow-ups (stop confirm, result focus, Justice questions)
  - **ID**: citizenship-test-followups
  - **Tags**: citizenship, web, a11y
  - **Details**: Found by the 3 judges on PR 31 (2026-11-29); each scored 8. (1) "Stop the test" ends a 45-minute mock at once, with no confirm. (2) After finish or time-up, focus drops to the page body, not the Result heading. (3) Justice has 4 questions; some "why" notes only name the source. (4) "Who holds office now" goes stale: re-read the 9 office-holder facts before each real test. Round 4 judges (PR 33, 7 and 7) added: (5) the right answer is the longest choice in 54 of 109 four-choice items (50 %, chance is 25 %), so a guesser who picks the longest scores too high: even out lengths to 35 % or less; (6) no Oath of Citizenship question; (7) label the 4 Ontario and Toronto items as such and cite ola.org, not ontariondp.ca; (8) show the saved missed count on the practice screen.
  - **Files**: `web/src/views/CitizenshipTest.tsx`, `web/src/citizenship/questions.ts`, `web/src/test/views.test.tsx`
  - **Hypothesis**: no mock run is lost to one stray click, and keyboard users land on the result; vitest cases for each fail before and pass after.
  - **Measurement**: `cd web && pnpm vitest run src/test/views.test.tsx -t citizenship`
  - **Success**: new cases for the stop confirm and Result focus pass, Justice has 6 or more questions, and the key is the longest choice in 35 % or less of four-choice items.
  - **Pivot**: if a stop confirm slows real practice runs, drop it and save a stopped run as "not finished" instead.
  - **Anchor**: Nielsen 1994, heuristic 5 (error prevention); WCAG 2.2 SC 2.4.3 (focus order).

- [ ] Grocery browser steps wait for product cards, not a fixed sleep
  - **ID**: grocery-wait-for-cards
  - **Tags**: grocery, speed
  - **Details**: Moved from sidequest on 2026-11-22. Uber Eats and DoorDash steps slept 5-6 s per page (25 pages a run). `cardsReady()` in `skills/grocery-cart/cart.js` polls for the first card for up to 6 s. The measurement needs one live grocery run in the owner's signed-in Chrome: ask Claude to order groceries for 5 items on Uber Eats and DoorDash, then time the browser batches.
  - **Hypothesis**: a 5-item, 2-app search drops from about 3 min to under 2 min.
  - **Measurement**: the browser batch times in `node ~/.config/agentbrew/scripts/agent-perf.mjs report --session <id>` for that run.
  - **Success**: under 2 min.
  - **Pivot**: pages still render late, so keep the sleep.
  - **Anchor**: Card, Moran, Newell 1983, keystroke-level model (task time).

- [ ] Loyalty points and miles show in cashcast next to the money
  - **ID**: points-awardwallet-connector
  - **Tags**: points, connector, strategy
  - **Details**: Owner choice 2026-11-22 ("plan it as a task"): travel points are money-like
    value, but today they live only in a separate AwardWallet skill outside cashcast. Add an
    AwardWallet connector: `connectors/awardwallet.toml` + `connectors/playbooks/awardwallet.md`,
    a consent scope for the AwardWallet Business API (`engine/src/core/consent.rs`, exits table in
    `docs/privacy.md`), an API client in `engine/src/api.rs` that saves the
    `GET https://business.awardwallet.com/api/export/v1/connectedUser/<id>` reply unparsed into
    the inbox (rule 7), a reader for it, and `bin/cashcast points` (program, kind, balance, elite
    status, expiry, last update error), with a parity row, an e2e story and a web view row.
    Key and user id go in the person's `.env` (`AWARDWALLET_API_KEY`, `AWARDWALLET_USER_ID`);
    only the owner adds them. Without them the command names the missing key and the setup step.
    Later: value points in dollars with a sourced cents-per-point fact in `knowledge/data/` and
    let `cards now` count them.
  - **Files**: `engine/src/api.rs`, a new `engine/src/points.rs`, `engine/src/core/commands.rs`,
    `engine/src/core/cli.rs`, `connectors/`, `tests/e2e/`, `web/src/views/`
  - **Acceptance**: a synthetic AwardWallet reply fixture with canary program names gives the
    right table; a canary never reaches any other output; no key means one clear setup line.
  - **Hypothesis**: questions about points answered from cashcast instead of a separate skill go
    from 0 of N to N of N, and the owner sees points beside cash in one place.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test points` and
    `scripts/e2e.sh points`; in use, the `points` event count in `.metrics/events.jsonl`.
  - **Success**: tests green, and at least one real `points` run a month after the owner adds the key.
  - **Pivot**: if the Business API needs a paid plan the owner does not want, read the
    AwardWallet CSV export into the inbox instead of the API.
  - **Anchor**: Basili, Caldiera, Rombach 1994 (Goal Question Metric).
  - **Moved**: 2026-12-22 to P3: a new feature, not a money number users rely on today, so it serves neither the floor nor the AI quality track.

- [ ] Helper agents save the red and green test runs and the gate log they cite
  - **ID**: helper-evidence-logs
  - **Tags**: agents, evidence, skill
  - **Details**: Found 2026-12-06 by the delivery-evidence and privacy goal judges. A helper
    agent's PR said "each test failed before its fix" and "full check.sh passed", but saved no
    log, so the goal report could cite only the helper's words. Add a step to the cashcast skill
    (or `AGENTS.md` Delivery): save the failing run, the passing run and the `scripts/check.sh`
    tail under the private reports folder, and cite the paths in the PR validation block.
  - **Files**: `AGENTS.md` (Delivery), `.claude/skills/cashcast/SKILL.md`
  - **Acceptance**: the rule is in the doc; the next helper-built PR cites 3 log paths
  - **Hypothesis**: saved logs let a judge check red-before-green without trusting a summary
  - **Measurement**: count of helper PRs in the next 2 weeks whose body cites the 3 logs
  - **Success**: all of them
  - **Pivot**: if helpers skip it, add a check to `scripts/check.sh` that writes the gate tail
    to a fixed path on every full run
  - **Anchor**: ISA 500 (2009), audit evidence: appropriateness and independence of sources;
    judge findings, goal session 2026-12-06
  - **Moved**: 2026-12-22 to P3: it is about agent housekeeping, so it serves neither the floor nor the AI quality track.

- [ ] Paperwork and the citizenship judge share one presence-day counter
  - **ID**: paperwork-one-presence-counter
  - **Tags**: paperwork, refactor
  - **Details**: Found 2026-11-22 in the move from sidequest. `engine/src/paperwork/store.rs`
    and `engine/src/paperwork/citizenship/answers.rs` each count days in Canada (1,095 needed,
    half credit before PR capped at 365, the earliest sign day). Two copies can drift apart.
  - **Files**: `engine/src/paperwork/store.rs`, `engine/src/paperwork/citizenship/answers.rs`
  - **Acceptance**: one function, called by both; a synthetic test feeds the same trips to
    `paperwork presence` and `citizenship answers` and gets the same count and sign day.
  - **Hypothesis**: copies of the counter fall from 2 to 1, with 0 test changes in results.
  - **Measurement**: `rg -c "1095|1_095" engine/src/paperwork` and
    `cargo test --manifest-path engine/Cargo.toml --test paperwork --test citizenship`
  - **Success**: one counter, all tests green
  - **Pivot**: if the two rules really differ (sign day vs application day), keep both and
    name the difference in each function
  - **Anchor**: Hunt & Thomas 1999, *The Pragmatic Programmer* (DRY)
  - **Moved**: 2026-12-22 to P3: it is a tidy-up with no change for users, so it serves neither the floor nor the AI quality track.

- [ ] `cards bills`: one reminder per biller when its plans share one card on file
  - **ID**: bill-cards-one-reminder-per-biller
  - **Tags**: cards, reminders
  - **Details**: Found 2026-11-30 (first real run). Two plans of one biller (an app store
    with two subscriptions) gave two switch reminders with the same title, though the biller
    keeps one card for every plan: one change moves both. The owner's titles were edited by
    hand to tell them apart.
  - **Files**: `engine/src/bills.rs` (`tasks_toml`), `knowledge/data/merchants.toml` (a
    `one_card = true` key), `engine/tests/bills.rs`
  - **Acceptance**: a failing synthetic test first: two plans of a `one_card` biller on the
    same card give one `[[tasks]]` block whose notes name both amounts and the summed gain.
  - **Hypothesis**: switch reminders per one-card biller fall from 2 (2026-11-30) to 1.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test bills`, and the
    count of `[[tasks]]` blocks per biller in `bin/cashcast cards bills`
  - **Success**: 1 block per one-card biller, with every plan's gain in it
  - **Pivot**: if billers with one card on file cannot be listed reliably, keep one block per
    plan and add the plan amount to each title
  - **Anchor**: Nielsen 1994, *Usability Engineering*, heuristic "match between system and the
    real world"
  - **Moved**: 2026-12-22 to P3: it only reduces duplicate reminders, so it serves neither the floor nor the AI quality track.

- [ ] Results page explains terms where they first appear
  - **ID**: results-page-visible-glosses
  - **Tags**: skill, weekly, results-page
  - **Details**: Found by the goal judges on the 2026-12-06 results page. Terms such as "Net cash flow miss", "Trailing-12 median", `edit --fixes` and `fetch plan` were explained only in a closed glossary.
  - **Files**: `.claude/skills/cashcast/SKILL.md` (results page rules), `commands/cashcast-weekly.md`
  - **Acceptance**: the skill says to gloss each term in plain words on first use in the visible text, and keep the glossary as a backup.
  - **Hypothesis**: visible glosses raise the plain-labels line to 8.
  - **Measurement**: the next session's goal retro (`~/.cache/agentbrew/run-goal/<session>.retro.md`), judge findings by name
  - **Success**: 0 plain-label findings
  - **Pivot**: if pages grow too long, link each term to its glossary entry instead
  - **Anchor**: Krug (2014), Don't Make Me Think: labels explain themselves
  - **Moved**: 2026-12-22 to P3: it is wording on the results page, so it serves neither the floor nor the AI quality track.

- [ ] The sync lists MoneyWiz scheduled entries, and `edit` can delete them
  - **ID**: moneywiz-scheduled-entries
  - **Tags**: moneywiz, edit
  - **Details**: Found 2026-11-30. The owner asked to delete all MoneyWiz scheduled entries
    (bills and paycheques MoneyWiz adds by itself). An agent deleted 12 by hand clicks, one
    pop-up menu each. Scheduled entries add rows the bank exports also add, so they make
    duplicates. Make `moneywiz sync --dry-run` count them, and add `moneywiz edit --scheduled
    delete` in `engine/moneywiz-writer` (Core Data, a backup first).
  - **Files**: `engine/src/moneywiz.rs`, `engine/src/moneywiz_edit.rs`, `engine/moneywiz-writer/`
  - **Hypothesis**: the time to clear scheduled entries falls from about 15 minutes of clicks
    to one command under 1 minute, with 0 left after it.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test moneywiz_edit
    scheduled` with a synthetic store, then a read-only count of scheduled entities.
  - **Success**: the test passes, and the count reads 0 after one run.
  - **Pivot**: if Core Data refuses to delete them outside the app, only count and warn.
  - **Anchor**: Basili, Caldiera, Rombach 1994 (GQM).
  - **Moved**: 2026-12-22 to P3: it is a new feature, so it serves neither the floor nor the AI quality track.

- [ ] Review nits from the 2026-11-22 citizenship reader fixes
  - **ID**: citizenship-reader-review-nits
  - **Tags**: paperwork, citizenship, quality
  - **Details**: Found 2026-11-22 in the fresh-context review of PR 22. (1) the PR card reader
    misses a French-only month ("01 JUIN 21"): `card_day` reads the first three letters;
    (2) `collect nomads` with one unreadable file next to a good one skips the bad file with
    no note; (3) a partial `put` marks the whole section as the owner's, so a collector can no
    longer refresh the other keys of that section, and `put` cannot remove one key of a section.
  - **Files**: `engine/src/paperwork/citizenship/collect.rs`, `engine/src/paperwork/citizenship/judge.rs`,
    `engine/tests/citizenship.rs`, `skills/citizenship-application/SKILL.md`
  - **Acceptance**: one failing synthetic test per nit first, then the fix; for (3) sources are
    kept per key, or the skill says how to hand a key back to the collectors.
  - **Hypothesis**: the three inputs stop losing data silently: 3 new tests go from fail to pass.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test citizenship`
  - **Success**: three new tests pass and parity shows 0 mismatches
  - **Pivot**: if per-key sources need a change to the sealed draft format, keep the section
    rule and only document it in the skill
  - **Anchor**: Beizer 1990, *Software Testing Techniques* (a regression test per defect)
  - **Moved**: 2026-12-22 to P3: it holds small review notes, so it serves neither the floor nor the AI quality track.

- [ ] Review nits from the 2026-11-22 MoneyWiz sync fixes
  - **ID**: moneywiz-sync-review-nits
  - **Tags**: moneywiz, quality
  - **Details**: Found 2026-11-22 in the review of the weekly sync fixes. (1) a sell trade with a
    commission rarely pairs with its cash leg in `add_pending_trades`; (2) `file_named` also
    matches PDF statements; (3) `rows_already` does not compare the payee.
  - **Files**: `engine/src/moneywiz.rs`, `engine/tests/moneywiz.rs`
  - **Acceptance**: one failing synthetic test per nit first, then the fix.
  - **Hypothesis**: false holds and false "already done" counts in the dry run fall to 0 on the
    three synthetic cases.
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test moneywiz`
  - **Success**: three new tests pass and parity shows 0 mismatches
  - **Pivot**: if a commission makes the pair ambiguous, keep the hold and name the trade in the report
  - **Anchor**: Fellegi & Sunter 1969, *JASA* 64(328) (record linkage with match weights)
  - **Moved**: 2026-12-22 to P3: it holds small review notes, so it serves neither the floor nor the AI quality track.

- [ ] `jobs compare` prints a table of break-even offers
  - **ID**: jobs-breakeven
  - **Tags**: jobs, engine
  - **Details**: Found 2026-12-22. Pay with stock often has no source a person may read. Then the
    useful answer is a table: for five pay levels in the home city, the pay that saves the same in
    the other city. Today that needs a side script, which the `job-compare` skill forbids. Add
    `jobs compare --offers 200000,300000,400000 --home-city toronto --city san-francisco`.
  - **Files**: `engine/src/jobs.rs`, `engine/src/core/cli.rs`, `engine/tests/jobs.rs`,
    `skills/job-compare/SKILL.md`
  - **Acceptance**: each row gives home pay, home savings and the matching pay away; `--rent-away`,
    `--fx` and `--filing` change it; it works without careerbrew
  - **Hypothesis**: the table removes the last side script from a job comparison
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test jobs break_even_table`
  - **Success**: each row, put back through `--pay`, saves the same in both cities within 500 dollars;
    the next written answer uses 0 side scripts
  - **Pivot**: if the option makes the command hard to read, print the table in every market report
  - **Anchor**: `docs/user-stories.md` US-43; Howard 1988 (decision analysis: value the threshold)
  - **Moved**: 2026-12-22 to P3: it is an extra table, so it serves neither the floor nor the AI quality track.

- [ ] `jobs compare` shows the result at the planned budget and at the real spending
  - **ID**: jobs-two-budgets
  - **Tags**: jobs, engine
  - **Details**: Found 2026-12-22. The report uses the planned budget alone. A different `--spending`
    can change the result, and only a careful reader makes that second run.
    When the ledger holds 12 months, add one block with the result and break-even at the monthly
    average.
  - **Files**: `engine/src/jobs.rs`, `engine/tests/jobs.rs`, `skills/job-compare/SKILL.md`
  - **Acceptance**: the block names both budgets; with less than 12 months of data it says so
  - **Hypothesis**: both budgets in one report stop an answer that holds only at the plan
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test jobs two_budgets`
  - **Success**: the test fails before the change and passes after it
  - **Pivot**: if one-off costs distort the average, use the median month
  - **Anchor**: Kahneman and Tversky 1979 (the planning fallacy)
  - **Moved**: 2026-12-22 to P3: it is an extra view, so it serves neither the floor nor the AI quality track.

- [ ] Judge the next job comparison again, after the fixes from judge round 2
  - **ID**: jobs-answer-rejudge
  - **Tags**: jobs, docs
  - **Details**: Found 2026-12-22. In the last judging round of the `job-compare` work, two of three
    judges scored 7 and the bar is 8. Every fix they asked for is merged (#129, careerbrew #1291) and
    each check they named passes, but no independent judge has read the fixed result. The rounds were
    used up. On the next comparison, run both judges once: the money judge (tax, costs, ranges) and
    the evidence judge (sources, samples, labels).
  - **Files**: `skills/job-compare/SKILL.md`, `tests/repo/job-compare-rules.sh`
  - **Acceptance**: both judges read one frozen answer; each finding is fixed in the skill or filed
  - **Hypothesis**: the rules added after round 2 lift both judges to the bar without new edits
  - **Measurement**: `bash tests/repo/job-compare-rules.sh`, then the `Score:` line of each judge
  - **Success**: the rules test passes and both judges score 8 or more on the first read
  - **Pivot**: if either scores under 8, add its finding as a rule and a pinned test, not as a one-off
    edit of the answer
  - **Anchor**: `skills/run-goal/references/goal-judges.md` in agentbrew ("When the rounds run out")
  - **Moved**: 2026-12-22 to P3: it asks for another agent review round, so it serves neither the floor nor the AI quality track.

- [ ] The job report shows the date of its exchange rate
  - **ID**: jobs-rate-date
  - **Tags**: jobs, engine
  - **Details**: Found 2026-12-22. The report says `1.4426 CAD per USD` with no date. The saved rate
    was three days old, and a newer one moved a result by about 1,000 dollars a year.
  - **Files**: `engine/src/jobs.rs`, `engine/src/core/cli.rs`, `engine/tests/jobs.rs`
  - **Acceptance**: the assumptions line gives the rate's date and source, or says `from --fx`
  - **Hypothesis**: a dated rate stops a reader from comparing two reports made at different rates
  - **Measurement**: `cargo test --manifest-path engine/Cargo.toml --test jobs rate_date`
  - **Success**: the test fails before the change and passes after it
  - **Pivot**: if the saved rate has no date in some paths, print `date unknown` and fix the store
  - **Anchor**: Wang and Strong 1996 (timeliness as a part of data quality)
  - **Moved**: 2026-12-22 to P3: it is a label on one report, so it serves neither the floor nor the AI quality track.
