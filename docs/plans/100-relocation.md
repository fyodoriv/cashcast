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
