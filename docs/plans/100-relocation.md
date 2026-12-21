# Relocation comparison · #100

**Hypothesis** — With one gross Ontario remote salary, a person can see how a move changes monthly savings and reopen the assumptions later.
**Measurement** — Run `cargo test --manifest-path engine/Cargo.toml --lib relocation -- --include-ignored` and `cd web && pnpm test relocation`. Check the Relocation table against hand-calculated synthetic cases.
**Success** — Six Canadian cities and at least two countries comparable, zero cent errors in fixture savings, zero lost scenarios after reload, zero private inputs sent to cost providers.
**Pivot** — If any case fails, revise the model. Withhold unsupported results. Preserve prior prices on every failed refresh.
**Anchor** — [Issue 100](https://github.com/fyodoriv/cashcast/issues/100) and [Vision](../VISION.md) on net total and boundaries.

1. [x] Isolate the branch and define the measurements.
2. [x] Compare Toronto, Montréal, Ottawa, Vancouver, Victoria and Calgary.
3. [x] Extend to countries and sync comparable source data.
4. [x] Verify edits, source dates, constraints, privacy and full gate.

The 14 focused Rust checks include the live public providers and offline
Numbeo contract. The browser check saved and reopened a synthetic scenario,
counted six city rows and four country-view rows including the baseline,
and checked the page width on a phone. The full local check and hosted
Linux and fresh-Mac checks passed on the feature commit. Recheck after
the final change to fit the headings.

## Personal city estimates

- Baseline: zero editable destination costs per scenario.
- Hypothesis: a person can reuse a dated rent or non-rent estimate after a price refresh without changing other places.
- Measurement: `cargo test --manifest-path engine/Cargo.toml --lib relocation` and `cd web && pnpm test relocation`. Check the monthly comparison and saved scenario.
- Success: both fields editable per destination, zero cent errors, zero lost edits, zero changes to unrelated rows and zero personal inputs in provider calls.
- Pivot: revise precedence or storage on one mismatch or disclosure.
- Anchor: [Issue 100](https://github.com/fyodoriv/cashcast/issues/100) and the owner's request for local estimates with source and date.

**Predicted** — Rent and other costs can be set independently with no effect on unrelated places.
**Observed** — 15 offline Rust checks and four focused UI tests passed. The tests cover saved edits, a provider price change, missing prices, zero rent, reset and switching the baseline.
**Match** — The measured cases met the prediction. The sync adapter still accepts no scenario inputs.
**Lesson** — Keep the estimates in the named scenario so different budgets can use the same price cache.

## Estimate date contrast

- Hypothesis: sharing the form palette keeps dates readable after a theme change. The date input currently inherits muted text over the browser's white background.
- Measurement: run `cd web && pnpm test a11y relocation` and compare the rendered foreground and background of the date control in both themes.
- Success: both themes reach at least 4.5:1, with zero regressions in editing or resetting dates.
- Pivot: if either ratio is below 4.5:1, revise the date control before shipping.
- Anchor: [WCAG 2.2 text contrast](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html).

**Predicted** — Both themes reach 4.5:1.
**Observed** — The original dark text pairing gave 2.34:1. The shared tokens give 13.34:1 in dark mode and 15.78:1 in light mode. The regression test failed on the old rule and passed with the fix.
**Match** — Both color pairs meet the target. All 11 focused checks passed.
**Lesson** — Native date fields need the form's background and foreground together, plus a matching calendar icon theme.
