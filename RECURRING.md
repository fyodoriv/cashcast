# Recurring tasks

Work that fires on a cadence instead of waiting in [GitHub Issues](https://github.com/fyodoriv/cashcast/issues). When a task
is due, ask the owner to start the review, then bump its `**Last-fired**:` date in the same commit.
These cadences are review due dates. Cashcast runs only at the owner's request.

## P1

- [ ] Monthly checkup, requirements audit and speed review
  - **ID**: monthly-checkup
  - **Cadence**: monthly
  - **Last-fired**: 2026-10-18
  - **Details**: Run `scripts/checkup.sh`. It runs the doctor, the cached gate, broken stories, the
    speed review (`scripts/metrics.sh`: file a task when a step got slower or the gate is over its
    120-second budget), open P0s, and the new-project requirements audit when it is due. Follow
    section 4 of `~/.claude/skills/new-project/references/requirements-map.md` for the audit. Read
    only code and docs; never open `private/`.

- [ ] Knowledge freshness
  - **ID**: knowledge-freshness
  - **Cadence**: monthly
  - **Last-fired**: 2026-10-18
  - **Details**: Run `bin/cashcast knowledge check`. For each stale file or estimate that a strategy
    section uses, follow `skills/knowledge-update/SKILL.md`. Each January, add the new tax year
    (`tax_ca_<year>.toml`) from the CRA indexation release.

- [ ] Check Canada's open-banking read access for the scripted banks
  - **ID**: open-banking-watch
  - **Cadence**: quarterly
  - **Last-fired**: 2026-12-06
  - **Tags**: privacy, fetch, research
  - **Details**: Plan in `docs/scripted-downloads-plan.md` ("Phase 5"). The Consumer-Driven
    Banking Act was replaced by Bill C-15 in 2026; read access has no date yet. Each quarter,
    check Finance Canada and the regulator for live read access, and whether a route exists
    where no third party keeps the owner's data. When one does, replace that bank's site script
    behind the `fetchers/src/site.ts` adapter.
  - **Files**: `docs/scripted-downloads-plan.md` (reuse table), `connectors/<id>.toml`
  - **Acceptance**: a dated line in the plan's reuse table each quarter; a bank moved to an API
    keeps the same `fetch run` output.
  - **Hypothesis**: once read access is live, at least 1 of TD, Scotiabank and CIBC moves from a
    site script to a standard API within 1 quarter, with 0 new privacy exits.
  - **Measurement**: the reuse table's dated status line; `docs/privacy.md` exits rows
  - **Success**: a checked status each quarter; a move within 1 quarter of launch
  - **Pivot**: if every route needs an accredited third party that keeps the data, stay on
    site scripts and record why
  - **Anchor**: DLA Piper 2026-04, "The new Consumer-Driven Banking Act explained"
