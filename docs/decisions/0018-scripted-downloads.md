# 18. Scripts, not an AI agent, sign in to bank sites and download exports

- **Status**: accepted
- **Date**: 2026-12-06

## Context

Until now the Sunday weekly and the month-end run asked an agent to open
each bank, card and broker site in Chrome, read balances off the page and
click the downloads (`skills/fetch-exports`, `skills/bank-balances`). Every
page it read went to the model provider: payees, amounts, names. The
`agent:browser-read` scope allowed it, but the owner wants no AI model to
see those pages at all. Canada has no open-banking read access yet
(`docs/scripted-downloads-plan.md`, "Phase 5"), and no bank here offers OFX
Direct Connect.

Options:

- **Keep the agent on the page**: works today, but every page reaches a
  model. Refused by the owner (2026-12-06).
- **An aggregator (Plaid, Flinks)**: a third party keeps the owner's
  sign-ins and data. Refused by the privacy rules.
- **Scripts with Playwright on this Mac**: the page stays in a local Chrome;
  the agent sees only fixed words and counts. Breaks when a site changes.

## Decision

1. `fetchers/` (TypeScript, `playwright-core`) holds one adapter
   (`src/site.ts`) and one file per site (`src/sites/<id>.ts`). Each site is a
   list of named steps with one landmark each. A missing landmark stops the
   run with reason `drift` and the step name; it never guesses.
2. The adapter starts the Chrome already on the Mac with a persistent
   profile per user and service under `~/.local/state/cashcast/browser/`,
   with `--use-mock-keychain --password-store=basic`. It never solves a
   CAPTCHA or hides that it is automated. A passkey or a code waits for the
   person in a visible window (`--headed`). In that window, a sign-in page
   the script does not know (a passkey prompt instead of the password
   form) is the person's to finish too; without a window it stops as drift.
3. Passwords are `op://` references in `cashcast.toml`, read with the
   1Password CLI at the moment of the fill. A plain value is refused.
   Access is scoped (2026-12-07): the owner refused the desktop
   integration, which gives a terminal session the whole account. The
   CLI reads only as a 1Password service account with read-only access
   to one vault that holds just the bank logins. Its token is
   `CASHCAST_FETCH_OP_TOKEN` in `private/.env`, which only the owner
   writes. `fetch run` hands it to the script as
   `OP_SERVICE_ACCOUNT_TOKEN`, removes every other `OP_` variable from
   the script's environment, and turns the desktop app unlock off
   (`OP_BIOMETRIC_UNLOCK_ENABLED=false`). The script calls `op` only when
   that token is set. With no token, no reference reaches the script and
   the person signs in in the window.
4. Files go straight into the inbox after a first-bytes check (an HTML
   page saved as `.qfx` is refused). Only the engine's readers parse them
   (AGENTS.md rule 7).
5. A page balance counts only when it equals the closing balance of a file
   from the same run (OFX `LEDGERBAL`, matched by the last 4 digits) and is
   in a sane range. Otherwise that account gets no transfer and the report
   says to type it (`--balance`). Checked balances go to
   `data/site-balances.json`, which `transfers` and `weekly` read when no
   `--balance` is given.
6. The script prints one JSON line with fixed words and counts. The engine
   (`engine/src/fetch_run.rs`) reads it strictly and relays nothing else. On
   a stop the adapter saves a masked page shape (tags and UI words only) for
   `fetch shape`, so an agent can fix a site file without seeing data.
7. `fetch run` needs the new 35-day scope `actions:site-fetch`. Each bank is
   opt-in with the setting `fetch.scripts` (`none` in the repo; the owner
   turns on `all`).

## Consequences

- The weekly runs `fetch run` first when `fetch.scripts` is on. The agent's
  browser steps remain only for a service that is off or stopped.
- Site changes cost upkeep: a `drift` stop names the step, and
  `fetch shape` shows what changed. Tests use synthetic pages built from the
  playbooks (`fetchers/test/sites/<id>/fixture.ts`, e2e US-40).
  `fetchers/test/site-hazards.test.ts` renames every link and button and
  signs every site out: each run must stop and save nothing.
- The synthetic pages copy the playbooks, not the real sites. Expect the
  first real headed run of a bank to stop at `drift`; fix that bank's
  selectors from its `fetch shape` output.
- The tests start Chrome, which an agent sandbox blocks: run
  `cd fetchers && pnpm test` (or `scripts/check.sh`) outside it.
- Each service's browser profile keeps that bank's signed-in session on
  disk (owner-only folder). Anyone using your Mac account could reuse it
  until the bank ends the session. Sign out in the window, or delete the
  service's folder, to end it.
- `fetch run` names a refused balance by its profile id, never by account
  digits; the digits stay in the balance file the engine reads and deletes.
- Running a script in a bank's site may be against its terms; the owner
  accepts this per bank by turning it on (2026-12-06).
- When open-banking read access arrives, a bank moves to an API behind the
  same adapter and the same `fetch run` output.

## TD account summary · 2026-12-13

EasyWeb may show account rows instead of the Accounts Overview heading.
Recognize the rows inside the summary table. Ignore group totals and convert
negative card debt to the amount owed. Keep the same per-account comparison
with the QFX. A sign-in page can also say My Accounts.

Wealthsimple can show a greeting and grouped lists without account digits.
Use Activity and Add account together to detect this page. Export activity
without mapping an unlabeled list by its order. The original labeled list
still supplies balances for cross-checking.

## Attended recovery · 2026-12-13

Each service needs its own result. A
separate weekly continuation should reuse that work without launching
the same browser scripts again. It must still check freshness, consent
and the date of each verified balance.

## Attended weekly runs

Use one headed batch for multiple pending providers. Since 2026-12-20 (owner
rule: one browser, with the password manager in it) the batch is one Chrome
window with a tab per provider, in the kept profile
`~/.local/state/cashcast/browser/<user>/shared`. The launcher asks Chrome to
install the 1Password extension there by itself (the profile's "External
Extensions" list), turns it on from Chrome's own extensions page, and copies
the person's 1Password app link file into the profile so the extension can
reach the 1Password app. The person unlocks and fills; the script never calls
the extension. The trade-off: the tabs share one cookie store, and the profile
keeps the banks' signed-in sessions on disk between runs (mode 700), as a
single-service profile already does. No service token or login reference
enters the batch. The engine locks
the user directory for the run, clears prior transfer inputs for each attempted
provider and validates one result per provider. It reports progress immediately
and writes checked balances in request order. A timed-out sibling cannot erase
a completed result. A single-service retry keeps its usual provider profile.
The owner handles prompts during manual login.
A headed batch with a kept profile starts Google Chrome as a plain process
(`fetchers/src/real-chrome.ts`: the profile, a debugging port read from
`DevToolsActivePort`, the mock keychain and basic password store; no
automation flag, extensions on), because banks looped the owner through
CAPTCHA when Playwright launched the window. Chrome starts on an empty page.
One short connection turns the 1Password extension on from Chrome's own
extensions page and disconnects; if the extension is missing the run prints
`password extension not ready` and goes on. Only then are the bank tabs opened
over Chrome's HTTP endpoint (`/json/new`), and the batch keeps those tab ids.
Nothing attaches while anyone may be signing in. The script reads only the
batch's own tabs from `/json/list` (a stray tab is ignored; URLs are never
printed). A tab is ready when its URL matches the explicit `SIGNED_IN_URL`
entry of its service, or when it left the URL it showed 10 s after start and
then stayed unchanged for 30 s (a sign-in moves through code pages, so a
short quiet time is not proof). Playwright then makes the one second
`connectOverCDP`, when every tab is ready or the wait deadline has passed; at
the deadline the usual heading checks decide, and a service that arrived by
deadline waits only one step more, not the full limit twice. A batch has at most two
connections. Not yet verified live: the extension enable on a fresh profile,
the two SIGNED_IN_URL patterns, whether the generic URL signal fires on each
bank, downloads over the CDP default context, the clean close, and the tab
pick after a bank redirect.
Once signed in, the script stops on unknown dialogs. Inspect the masked
outline and test a repair before retrying that service. Finish with
`weekly --after-fetch` to keep the freshness check without a second login.

## Account selection · 2026-12-13

Some download dialogs have a heading but no accessible dialog name.
Identify the heading inside the dialog. Choose the export format, select
all account groups, and wait for every requested file. A partial download
must stop the service before importing any of its new files.

### Scotia Quicken freshness · 2026-12-14

- Hypothesis: Recognizing the default deposit and card filename prefixes in the connector will remove false stale warnings when the export lacks an institution tag.
- Measurement: `cargo test --manifest-path engine/Cargo.toml --test app_tasks scotia_qfx`, then `bin/cashcast fetch plan`.
- Success: both synthetic downloads count as fresh, with zero false matches on unrelated exports. A dated live download must clear the stale warning.
- Pivot: one false match or one missed download requires a narrower rule or explicit mapping.
- Anchor: US-40, decision 0018 and the shared-format lookup in `engine/src/tasks/fetch.rs`.

### Member sign-in route (2026-12-14)

- Hypothesis. Starting on the member sign-in page avoids the generic error at the Sun Life host root.
- Measurement. Run `cd fetchers && node --test --test-name-pattern sunlife test/sites.test.ts` with a fixture that serves the dashboard only at the member route.
- Success. Both weekly and monthly exports pass and the attended route shows one sign-in form.
- Pivot. If either test fails or the form is absent, inspect the Canadian sign-in link again.
- Anchor. [Sun Life Canada](https://www.sunlife.ca/en/) client sign-in and the Sun Life playbook.

### Login dialog test timing (2026-12-14)

- Hypothesis. A one-second fixture step budget misclassifies a slow download after a cleared dialog. The standard fixture budget will allow both files while keeping the passkey delay longer than a step.
- Measurement. Run `cd fetchers && node --test --test-name-pattern "login dialog" test/site-hazards.test.ts` with a 1.2 second fixture download.
- Success. Three of three runs save both files after the dialog clears. No production timeout changes.
- Pivot. If any repeat stops, inspect the download listener before changing test timing again.
- Anchor. The login dialog case in site-hazards.test.ts and the shared defaults in helpers.ts.

### Attended weekly sign-ins · 2026-12-14

- Hypothesis. One Chrome launch for the pending providers lets the owner sign in without waiting for each export.
- Measurement. Run `node --test fetchers/test/open-signins.test.ts` with a fake launcher and `bash tests/repo/weekly-expectations.sh`.
- Success. One launch per nonempty valid batch, one tab per distinct provider, zero launches for empty or invalid input. A single retry opens only its own tab.
- Pivot. Any extra tab, unlisted URL or serialized sign-in prompt fails the change.
- Anchor. The weekly attended workflow and the service registry in `fetchers/src/sites/index.ts`.

### Per-bank checks and CIBC form readiness · 2026-12-14

- Hypothesis. A test folder per bank and a registry check will make a missing fixture or untested adapter fail before a browser starts. CIBC currently chooses a form from a single visibility check. Waiting for either supported form should let late controls load on each account.
- Measurement. Run `node --test fetchers/test/registry.test.ts` and `heavy-run node --test --test-name-pattern 'cibc:' fetchers/test/sites.test.ts` using synthetic pages.
- Success. All eight scripts match their connector, playbook, test folder and start page. Each CIBC layout saves both exports, even if each account change delays the controls. Zero balances inferred from grouped accounts.
- Pivot. Any missing bank, partial export, wrong format or guessed balance fails this approach. Keep the current time limits and inspect the selected account and form before retrying.
- Anchor. The CIBC playbook requires a separate Quicken export per account. US-40 requires canary and drift checks on every scripted site.

### Local model for unknown pop-ups · 2026-12-20

- Hypothesis. A model on this computer can sort an unknown pop-up as safe to close, so a survey or promotion no longer needs a person or a cloud agent to read a masked outline.
- Measurement. Run `node --test fetchers/test/popup-reader.test.ts` and `node --test --test-name-pattern 'local model' fetchers/test/site-hazards.test.ts`. They use a fake Ollama on loopback and a canary string.
- Success. Zero requests to a non-loopback host. The pop-up text appears in no returned value and no output line. A dismissal needs the label `dismiss` and a button on the fixed safe list. At most 2 dismissals per service run. A timeout, bad JSON or odd label stops the run as before (`unknown-popup`).
- Pivot. Any request off the computer, any text in output, or any click on Accept, Agree, Continue, Confirm, Submit, Pay, Send or Transfer removes this feature.
- Anchor. `fetchers/src/popup-reader.ts`. Settings: `CASHCAST_POPUP_MODEL` (default `llama3.1:8b`, `off` disables) and `CASHCAST_OLLAMA_URL` (loopback only). The run prints the fixed line `popup: local model said dismiss`.
