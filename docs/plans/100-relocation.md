# Relocation comparison · #100

**Hypothesis** — With one gross Ontario remote salary, a person can see how a move changes monthly savings and reopen the assumptions later.
**Measurement** — Run `cargo test --manifest-path engine/Cargo.toml relocation` and `cd web && pnpm test relocation`. Check the Relocation table against hand-calculated synthetic cases.
**Success** — Six Canadian cities and at least two countries comparable, zero cent errors in fixture savings, zero lost scenarios after reload, zero private inputs sent to cost providers.
**Pivot** — If any case fails, revise the model. Withhold unsupported results. Preserve prior prices on every failed refresh.
**Anchor** — [Issue 100](https://github.com/fyodoriv/cashcast/issues/100) and [Vision](../VISION.md) on net total and boundaries.

1. [x] Isolate the branch and define the measurements.
2. [x] Compare Toronto, Montréal, Ottawa, Vancouver, Victoria and Calgary.
3. [x] Extend to countries and sync comparable source data.
4. [ ] Verify edits, source dates, constraints, privacy and full gate.
