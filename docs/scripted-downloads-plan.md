# Scripted downloads: no AI model on bank sites

Status: phases 0 to 4 built on 2026-12-06 (decision 0018, `fetchers/`,
`bin/cashcast fetch run`), tested on synthetic pages. Left: the owner's first
real runs ([`scripted-downloads-live`](https://github.com/fyodoriv/cashcast/issues?q=is%3Aissue+scripted-downloads-live)) and the quarterly
open-banking check (`RECURRING.md` `open-banking-watch`).

## Goal

Today an AI agent signs in to each bank in the owner's Chrome, clicks through
downloads and reads balances. Every page it opens reaches the model provider
(privacy exits `actions:browser` and `agent:browser-read`).

After this plan:

- Plain scripts on this Mac sign in, download and read balances.
- Files go straight into `private/users/<you>/inbox/`; balances go straight
  into `private/users/<you>/data/`.
- The agent runs only `bin/cashcast` commands and sees their redacted output
  (counts, file names, totals, "matches the bank").
- No page text, screenshot, payee or balance reaches a model on the way.

The owner still does what only a person can do: passkeys, 2FA codes, CAPTCHAs,
consent grants and every money move.

## Owner decisions (2026-12-06)

| Question | Decision |
|---|---|
| Bank terms | Each bank's script has its own switch (`[fetch.<service>] enabled` in `cashcast.toml`). The owner's file turns every bank on. The repo default for a new person stays off, so each person opts in. |
| Passwords | The 1Password CLI (`op`) fills the password when the saved sign-in has expired. It asks for Touch ID each time. Passkeys and 2FA codes stay with the owner. |
| Balances that plan transfers | Cross-check, then refuse on a mismatch (see "Balance cross-check"). |
| Wealthsimple fallback | Approved: if the passkey flow fails in an automated browser, phase 3 may use Wealthsimple's private GraphQL API in TypeScript. It can break without notice and may breach the terms. |

## What we have today

| Service | Weekly | Monthly | Balances | Route today |
|---|---|---|---|---|
| Wealthsimple | Activity CSV (all accounts, one dialog) | monthly statement CSVs | chequing, card, investment totals | agent in Chrome; passkey from the owner |
| Scotiabank | QFX/CSV per account and period | statement PDFs (page API, blob tabs), Smart Investor PDFs | chequing, cards | agent in Chrome; account links ignore synthetic clicks |
| TD | one QFX for all accounts (Accounts Overview) | e-statement PDFs (page API, base64) | chequing, cards | agent in Chrome; promo pop-up after sign-in |
| CIBC | QFX per account (stable form: account, dates, Quicken) | none | chequing, cards | agent in Chrome; promo pop-up after sign-in |
| E*TRADE | brokerage: API already (`api download etrade`) | stock plan statement ZIP, Benefit History, Gains & Losses (`.xlsx`) | API (`api balances etrade`) | API + agent in Chrome |
| Sun Life | transaction history built in the page (`connectors/scripts/sunlife-history.js`) | statement PDFs | plan value | agent in Chrome (sunnet.sunlife.com); SMS code |
| PayPal | activity CSV (report builds for minutes) | none | API (`api balances paypal`) | agent in Chrome; passkey (task `paypal-passkey-signin`) |
| Casa | accounting CSV | none | BTC in the vault (`api record casa`) | agent in Chrome |
| Wise, Kraken | API | API | API | no browser (`engine/src/api.rs`) |

## Reuse first: what exists, and what we adopt

| Option | What it gives | Privacy cost | Verdict |
|---|---|---|---|
| Official bank API | TD, Scotiabank, CIBC and Wealthsimple publish none for personal accounts (each playbook's `## API`) | none | not available |
| OFX Direct Connect | banks push QFX to a client on request | none: Mac to bank | **not offered** by Canadian banks; Quicken Canada gets Web Connect (manual QFX) only ([Quicken community](https://community.quicken.com/discussion/7947525/direct-connect-for-canadian-banks)) |
| Canada's consumer-driven banking (open banking) | standard read APIs with consent | goes through an accredited third party | read access targeted for 2026, law replaced by Bill C-15 in 2026, no date yet ([DLA Piper, 2026-04](https://www.dlapiper.com/en/insights/publications/2026/04/the-new-consumer-driven-banking-act-explained)). **Watch it**: revisit each quarter (Phase 5) |
| Aggregators (Plaid, Flinks, Wealthica, Quicken Express Web Connect) | one API for all banks | the aggregator holds your sign-in or a token and copies every transaction to its cloud; banks say screen-scraping aggregators can breach the customer agreement | **reject**: it is the same exit we are closing, moved to a company instead of a model |
| Unofficial Wealthsimple GraphQL client ([`ws-api`](https://pypi.org/project/ws-api/)) | balances and activity without a browser | none beyond Wealthsimple; but unofficial, can break or breach terms, and Python (repo rule: 0 Python lines) | **fallback, approved by the owner 2026-12-06**: a TypeScript client for the same GraphQL calls if the passkey browser flow fails (Phase 3 pivot) |
| E*TRADE and PayPal APIs | official REST | none beyond the service | **keep and extend** (already in `api.rs`) |
| **Playwright** (`playwright` npm, Microsoft, Apache-2.0) | drives a real Chrome: trusted mouse and keyboard input, download events, persistent profiles, `addLocatorHandler` for surprise pop-ups, request context that shares the sign-in cookies, trace files | none: runs on this Mac and talks only to the bank | **adopt** for every service with no API |
| Rust WebDriver crates (`fantoccini`, `chromiumoxide`) | browser control from the engine | none | reject: weaker download, pop-up and passkey support; Playwright is the expert tool |
| Puppeteer | Chrome control | none | reject: Playwright covers it, plus `addLocatorHandler` and better downloads |

Decision: **API where one exists, Playwright for the rest, a hand step when
neither works.** Wrap Playwright behind one small adapter (`fetchers/src/site.ts`)
so an official open-banking API can replace a site script later without
touching the engine.

## Route per service

| Service | Route | Weekly | Monthly | Balances | Owner's part |
|---|---|---|---|---|---|
| CIBC | Playwright | QFX per account from the download form (`select` account, date range, Quicken) | none | My Accounts list | 2FA when CIBC asks |
| TD | Playwright | Accounts Overview **Download** QFX; card page for older periods | e-statements through the page's own `documentlist` / `documentdetail` calls with `page.request` (same cookies) | My Accounts list | 2FA when TD asks |
| Scotiabank | Playwright | QFX/CSV per account and period | statements through `/my-accounts/api/statements` with `page.request`; Smart Investor forms posted with `page.request` (no blob tabs needed) | Accounts list | 2FA |
| Wealthsimple | Playwright, headed | Activity export: one dialog, every account's CSV | monthly statement CSVs (Profile > Documents) | home page totals | **passkey** each sign-in (Touch ID in the window) |
| Sun Life | Playwright | run the existing `sunlife-history.js` logic as the script's own step (no agent tool needed) | statement PDFs | plan value | SMS code |
| E*TRADE | API + Playwright | API (as today) | stock plan ZIP, Benefit History, Gains & Losses | API | OAuth verifier, sign-in 2FA |
| PayPal | API first | Transaction Search API (`api-transaction-search`, needs a live app) | none | API | create the live app once; else Playwright with passkey |
| Casa | Playwright | accounting CSV | none | vault BTC | Casa sign-in (email link or 2FA) |
| Wise, Kraken | API | as today | as today | as today | none |

Balances that the scripts read go to `data/site-balances.json` (date, profile
id, amount, source), after the balance cross-check below. `bin/cashcast weekly` and `transfers` read that file, so
the agent no longer passes `--balance ID=AMOUNT` and never sees the numbers
before the engine does. A row read on a page
with no file to compare is saved as `page_only`, and a refused one as `held`
(cents, sign, reason and profile id, no account digits). Neither reaches a plan
on its own. A typed `--balance` is added to the saved ones and wins
for its own id. An account with no balance sends
nothing, and a hub with none gets nothing back.

A second source can also verify a balance (`engine/src/second_source.rs`):

- **Same card, other number.** When the page's number is in no file, the only
  other number linked to the same profile id that is in the run's files is
  checked. A different size is a mismatch. With several other numbers in the
  files, one that disagrees is a mismatch too.
- **A dispute blocks the id.** A download that disagrees, or two downloads that
  give different amounts for one profile id, leave the whole id unverified. Two
  profile entries that name one MoneyWiz account get nothing from it.
- **MoneyWiz**, read after the import and the sync. A page-only or no-file
  balance must equal to the cent the balance of the profile entry's `moneywiz`
  account on the fetched day. A card with no sign takes MoneyWiz's sign. An
  account named in `[moneywiz.balances]` counts only when its posted rows alone
  explain the balance: opening balance 0, no pending row and no correction.
  Otherwise its balance came from a site read. A download that disagrees is
  never overridden.
- **Cards without a MoneyWiz name.** A wallet card can use its export name
  from `accounts` if only that card uses it and `[moneywiz.accounts]` maps
  exactly one MoneyWiz account to it. That account must be an active CAD
  credit card with a posted transaction by the day of the read. An opening
  balance or a Cashcast correction alone cannot verify it. The check leaves
  the profile and settings unchanged.
- **An unlinked card** is checked when the page shows one unlinked card and the
  profile holds one card of that bank with no link, and the balance is not zero.

## Sign-in without an AI and without passwords in files

Order of preference:

1. **A persistent browser profile the owner signs in to.** Playwright
   `launchPersistentContext` with a profile folder outside the repo
   (`~/.local/state/cashcast/browser/<service>/`, mode 700). The first run is
   headed: the owner signs in by hand and ticks "remember this device". Later
   runs reuse the cookies; most banks then skip 2FA and some skip the password.
   Started with `--use-mock-keychain --password-store=basic` (owner rule), so
   Chrome never touches the macOS login keychain.
2. **The 1Password CLI (`op`) for the password** (the owner's choice, 2026-12-06),
   when the saved sign-in has expired. Each service names its item (`cashcast.toml` `[fetch.<service>] password = "op://Vault/Item/password"`,
   a reference, never a value). `op read` asks for Touch ID each run. The
   script types the value into the field and holds it in memory only; it is
   never logged, printed, traced or saved. Playwright traces are off on sign-in
   pages.
3. **Passkeys, 2FA codes, CAPTCHAs: the owner, in the open window.** The script
   prints one plain line ("TD: type the code TD sent you in the TD window. Waiting
   up to 5 minutes.") and sends a macOS notification, then waits for the
   landmark of the signed-in page. It never reads, solves or forwards a code.
   No stealth plug-ins and no CAPTCHA solving: if a site blocks automation, that
   service falls back to a hand step.
4. **Never:** passwords in `.env`, the repo, a plain file or the profile folder;
   the macOS keychain written by the script; an agent typing anything on a bank
   page.

A scheduled Sunday run needs a person for the passkey and 2FA steps. It starts
headed, notifies the owner once, does every service that needs nobody first,
and lists the rest as "waiting for you" with one command to resume
(`bin/cashcast fetch run --waiting`).

## What reaches the agent

The script prints one JSON line per service, and `bin/cashcast fetch run`
turns it into text:

```text
td: ok, 1 file (ofx), balances for 3 accounts saved
scotiabank: stopped at step "open account" - the page changed (selector drift); nothing saved
wealthsimple: waiting for you - approve the passkey in the Wealthsimple window
```

It holds the service, the step reached, file count and format, and the count of
balances saved. Never an amount, a payee, an account number, page text or a
screenshot. A failure saves a **masked page shape** for repair (tags, ids, roles,
labels, text masked to `a`/`9` as `bin/cashcast columns` does) into
`private/users/<you>/out/fetch-shapes/`, which only the owner opens.

## Balance cross-check (before any transfer plan)

A site change could make a script read the wrong figure without failing, for
example "available credit" instead of "amount owed". The transfer plan must
never use such a figure.

The engine accepts a script balance only when both hold:

1. It equals the closing balance in the file the same run downloaded for that
   account (QFX `LEDGERBAL`, a statement's closing). A card's sign matches the
   file's sign. When the file is older than the site (a CIBC or TD download
   leaves out the last few business days), the engine subtracts the rows the
   file lacks, if any; when it cannot explain the gap, the check fails.
2. It is in a sane range for that account kind: a card owes at most its limit
   from `profile.toml`, and chequing is not negative beyond its overdraft.

One exception, by service name (`OWN_PAGE` in `engine/src/fetch_run.rs`, today
Wealthsimple): its downloads hold no closing balance, but its script reads the
last digits and the balance from the account's own page. That balance stands
when the site gave exactly one account of that kind and no file covers it. A
file that disagrees still refuses it. The report says "read on the site, no file
to compare". Such a balance never reaches a transfer plan: the plan asks for it
typed and says why, and the weekly status does not count such a card as
verified. A saved Wealthsimple row with no `page_only` flag counts as page-only.

The report also says, in fixed words:

- **A skipped account** by its profile name, or its kind and "not linked to a
  profile". The script marks its row `skipped` in the balances file.
- **Allow not clicked** in the owner's Chrome: "Click Allow in Chrome", once for
  all services. Other `blocked` stops keep the 1Password advice.
- **An old PayPal report**: how many days ago it ends.

On a failure, `transfers` and `weekly` plan nothing for that bank and print
"TD: the balance on the site and in the download differ - check TD yourself".
Nothing falls back to an older balance.

## Site changes fail closed

Each script is a list of named steps. Each step waits for its landmark (a role
and accessible name, not a CSS path) with a short timeout. If the landmark is
missing, the run stops that service, saves nothing half-done, and says which step.

| Hazard seen | Handling |
|---|---|
| Selector drift | role-and-name locators; one landmark per step; stop with the step name; masked shape saved for the fix |
| Promo pop-ups after sign-in (TD, CIBC, 2026-12-06) | `page.addLocatorHandler` with each site's known close buttons ("No thanks", "Close", "Remind me later"); a pop-up that is not on the list stops the run ("unknown pop-up") instead of a guess click |
| Scotiabank links ignore synthetic clicks | Playwright clicks send real mouse input (trusted events) at the element's position; no `element.click()` from page JavaScript |
| Scotiabank statement PDFs open as blob tabs | skip the tab: fetch the PDF from the page's own statements API with `page.request`; fallback: an init script that keeps `application/pdf` blobs from `URL.createObjectURL` |
| Wealthsimple passkey | headed window; the owner approves; the script waits for the signed-in landmark, up to 5 minutes |
| Duplicate file names (`accountactivity.qfx`, " (1)") | the script names each file itself (`td-<profile id>-<date>.qfx`) and writes straight into the inbox; `~/Downloads` is not used |
| Wrong file (an HTML error page saved as `.qfx`) | check the first bytes (`OFXHEADER`, `%PDF`, CSV header) before saving; otherwise fail |
| Bank session timeout mid-run | detect the sign-in page landmark; mark "waiting for you", never loop sign-ins |
| Two failures in a row | stop that service for the run (same rule as `fetch-exports` today) |

A weekly **canary** run (Phase 4) tries only the landmarks of each signed-in
site, with no download, and reports drift before Sunday.

## Tests without real accounts

- **Synthetic site fixtures** in `fetchers/test/sites/<service>/`: small HTML
  pages written by hand from masked page shapes (never saved from a real page),
  holding canary strings (`CANARY-TD-PAYEE`, `CANARY-BALANCE-9999`). Rule 8.
- Playwright routes each real host (`https://easyweb.td.com/**`) to the fixture,
  so the same script and locators run against the fixture.
- Each fixture set has variants: happy path, promo pop-up, unknown pop-up,
  missing button (drift), session expired, HTML instead of QFX, blob PDF.
- The `run()` helper removes its temporary fixture and work folders after the
  test file finishes, so assertions can still read them during the test.
- Leak test: after a run, no canary appears in stdout, stderr, the JSON line,
  logs or the trace; canaries appear only in the inbox file and
  `site-balances.json`.
- The engine side gets a Rust test for `fetch run` output and for reading
  `site-balances.json`, and an e2e story (`tests/e2e/us-NN-scripted-fetch.sh`)
  with a fake fetcher.
- Runs in CI on Linux with Playwright's Chromium; no network (routes fail closed
  for any unrouted host).

## Where it lives

| Part | Place | Why |
|---|---|---|
| Site scripts | `fetchers/` (new TypeScript package: `src/site.ts` adapter, `src/sites/<service>.ts`, `test/`) | Playwright is a Node library; repo rule 15 keeps TypeScript for browser work and Rust for logic; 0 Python lines |
| Launcher, consent, output | `engine/src/fetch_run.rs` and `engine/src/core/commands.rs` (`fetch run [SERVICE…] [--waiting] [--headed]`) | Rust owns consent checks, paths and the redacted report |
| Balances file | `private/users/<you>/data/site-balances.json`, read by `transfers` and `weekly` | data/ is for the app; agents never open it |
| Profiles | `~/.local/state/cashcast/browser/<service>/` | outside the repo and outside `private/` sync |
| Steps per service | `connectors/<id>.toml` `fetch` table (steps, landmarks, known pop-ups); the playbooks keep the hand steps | one place per service, as today |
| Consent | new scope `actions:site-fetch` (35 days): "scripts on this Mac sign in to your banks and save files and balances locally; nothing goes to a model" | the owner grants it once a month in Terminal |
| Docs | `docs/privacy.md` exits table (new row; `agent:browser-read` and `actions:browser` rows say they are retired for downloads), a decision record `docs/decisions/0018-scripted-downloads.md`, `.gitignore` `!fetchers/` lines, README commands | AGENTS.md rules 9, 11 |

Privacy rules stay as they are:

- Rule 1: the agent never opens the inbox; the script writes into it.
- Rule 7: scripts save downloads unparsed, like API clients.
- Rule 7 also limits who reads raw rows. The one exception is the balance
  figure, read from the page and written to `data/`. The decision record names it.

The public-repo gates (`scripts/public-readiness.sh`) cover `fetchers/` like
the rest of the code. Fixtures hold only synthetic values.

## Phases, by value

Value = browser minutes saved each week, times how much the page shows the
model. CIBC and TD come first: they have stable forms and no passkey, and
together they hold most card rows.

### Phase 0: groundwork (decision, consent, adapter, one fake site)

`fetchers/` package, `site.ts` adapter (persistent profile, mock keychain,
landmark steps, pop-up handler, file checks, JSON line), `fetch run` in the
engine, `actions:site-fetch` scope, the per-bank switch, `op://` password
references, decision 0018, privacy exits row, a fake
site fixture with canaries and the leak test.

### Phase 1: CIBC and TD (QFX and balances)

Weekly QFX and balances for both, through the adapter. `site-balances.json` is
read by `transfers` and `weekly`. The balance cross-check ships here. TD e-statements through `page.request`.

### Phase 2: Scotiabank

QFX/CSV per account, statements and Smart Investor PDFs through the page's own
calls, balances. Proves trusted clicks and the blob-PDF fallback.

### Phase 3: Wealthsimple

Headed run with passkey: Activity export (all accounts), monthly statement CSVs,
balances and investment totals (replaces `api record wealthsimple` by hand).

### Phase 4: the rest and the switch-over

Sun Life (history script moved into the adapter, statements), E*TRADE stock plan
files, Casa, PayPal (API first). The Sunday weekly and the monthly use
`fetch run`; the skills (`fetch-exports`, `bank-balances`, the weekly section)
drop the agent's browser steps; the weekly canary run reports drift.

### Phase 5: open-banking watch

Each quarter, check whether Canada's consumer-driven banking read access is live
and whether a route exists that needs no third party to hold your data. Swap a site
script for it behind the same adapter when it does.

## Risks

- **A wrong balance steering a transfer.** A layout change can make a script
  read the wrong figure without failing. The balance cross-check refuses to plan
  for that bank. A recorded balance of the refused read's day or older never
  fills that account either; a typed `--balance` or a newer record does. A
  failed or cancelled re-run keeps the refusal (`refused_before`: profile id,
  day and reason, no amount) until a run reads that account again. The
  forecast's opening cash does not use site reads, so a refusal does not change
  it.
- **A second source that is not one.** A balance typed or edited by hand in
  MoneyWiz to match a site, or a `[moneywiz.balances]` line that was removed
  after it set a balance, is not seen: it counts as agreement
  ([issue 318](https://github.com/fyodoriv/cashcast/issues/318)).
- **Not proven on a bank.** The second-source checks ran on synthetic data only.
  No real bank site has tried them yet.
- **Bank terms.** Automated access to online banking may breach a bank's
  customer agreement. Worst case: a locked account, a fraud review, or a weaker
  claim after a fraud loss. The scripts run on the owner's own Mac, for the
  owner's own accounts, at human pace, with no shared credentials. Each bank has
  its own switch (`[fetch.<service>] enabled`). The owner turned them all on
  (2026-12-06).
- **Sessions on disk.** The saved profiles hold live bank session cookies. Malware
  on the Mac could reuse them, as it could Chrome's own cookies today. Keep the
  folders at mode 700 on a FileVault disk.
- **Passwords in a process.** With `op`, a password sits in the script's memory
  for one sign-in. Traces, screenshots and logs stay off on sign-in pages, and a
  test checks for a canary password.
- **Repairs without the page.** An agent fixes a script only from masked page
  shapes. Some breaks will need the owner to look at the page.
- **The Wealthsimple private API** (if phase 3 needs it) can change without
  notice and may breach Wealthsimple's terms. The owner accepted this on
  2026-12-06.
- **Partial privacy gain.** No bank page reaches a model. `bin/cashcast` output,
  such as the transfer plan with its amounts, still does.
- **Bot detection.** A bank may block an automated Chrome. Do not evade it: that
  service returns to a hand step, and the plan says so in `fetch run` output.
- **Sessions still need a person** for passkeys and 2FA. The goal is no model on
  the page, not zero owner touches.
- **Maintenance.** Site changes will break scripts a few times a year. The
  canary and masked shapes keep a fix to minutes, without real data.

## Done check for the whole plan

A Sunday weekly and a month-end run where:

- `consent list` shows no `agent:browser-read` or `actions:browser` grant;
- the session transcript holds no bank page text or screenshot;
- every service in the route table is either "ok", "waiting for you" (the
  owner's own step), or a named hand step.
