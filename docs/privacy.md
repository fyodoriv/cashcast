# Privacy

The rule: a person's financial data stays on their computer. It leaves only
through an exit listed below, and only after that person says yes.

## Where data lives

| Path | What | Who reads it |
|---|---|---|
| `private/users/<name>/inbox/` | raw exports | the engine only |
| `private/users/<name>/data/` | aggregates (`summary.json`, `holdings.json`), journal, API balances and balances recorded from the browser (`api-balances.json`), market cache | the app; agents never open it |
| `private/users/<name>/data/site-balances.json` | balances `fetch run` read on bank sites, also the ones it refused, with their amounts. Owner-only (mode 600) | the app; agents never open it |
| `private/users/<name>/out/` | workbook, `strategy.md`, withheld reports | the owner; agents never open it |
| `private/users/<name>/profile.toml`, `cashcast.toml` | the person's answers | the owner, and an agent helping them |
| `private/users/<name>/consent.toml`, `.env` | grants, API tokens | the owner only; agents never edit them |
| `private/users/<name>/logs/` | content-free events and errors | anyone debugging |
| MoneyWiz's own database (`~/Library/Containers/com.moneywiz.*`) | your MoneyWiz ledger | the engine, from a temporary copy it deletes. Written only by `moneywiz edit` through Core Data, with your consent and settings (decision 0007). Agents never open it |
| `private/users/<name>/data/relocation-*.json` | Named salary and cost scenarios, and the last usable prices per provider. They persist across local server restarts. | the owner through Relocation |
| `private/users/<name>/docs/` | the owner's notes and records, for example the Notion copy in `docs/notion/` | the owner, in the web app's Documents view; agents never open it |
| `out/investment-strategy*.html`, companion Markdown, `data/investment-history/` | Per-user reports replaced in place and daily aggregate snapshots, mode 600. Retained until the owner removes them. No brokerage identifiers | Owner. Agent text requires both strategy and aggregate access |
| `data/moneywiz-sent.json`, `data/moneywiz-key`, `out/moneywiz-fixes.md` | keyed hashes (HMAC-SHA-256) of every link sent to MoneyWiz, with the day sent, never the rows; the random key for them; your list of rows to fix and conflicts. All mode 600 | the app; the owner only |
| `inbox/moneywiz-edits.toml`, `data/moneywiz-plan.json`, `data/moneywiz-backups/` | your edits; the resolved plan; database copies from before each edit | the app; the owner only |
| `private/out/web.json`, `private/out/web.log` | the running web app's port and link (the link holds the access token); its error log, never the link | the owner (`bin/cashcast` prints the link in a terminal); agents never open it, and the web app never prints the link to an agent |
| `private/settings.toml`, `private/users/<name>/data/changes-done.json` | app setting overrides; tasks you marked or ticked done (`changes done`, Reminders, Notion) | the app and the owner |
| `private/users/<name>/data/sync-state.json`, `logs/sync.log` | each sync target's last run, result and a hash of what it was sent; the hourly run's output | the app and the owner |
| `private/users/<name>/paperwork/` | sealed files (`.sqv`), and any plain leftovers, from the paperwork feature that moved to a separate app (decision 0024); cashcast never reads them | the owner, with the separate app; agents never open the folder |
| `private/` (no `users/`) | the original single-user layout, the user "default" | as above |

`transfers` and `weekly --status` read the MoneyWiz database on this computer
to check those balances. This check sends nothing off the computer.

Folders are mode 700, files 600. Git never tracks `private/` (the
`.gitignore` is an allowlist).

### Guided sessions

The app uses a new tab in the local Orca browser. The launch command supplies
the new server’s session key to that loopback tab through a short-lived,
owner-readable file. The launcher removes it on return. The key stays in
tab session storage with the selected person. The public launch URL contains no private link.

Weekly and Monthly read the same local progress record for the selected person.
It contains a date and step names, with no arguments or amounts. The next run
replaces it. An interrupted process releases its lock.

Weekly and Monthly share one completed read in memory for the current plan.
The app checks an opaque server revision before reuse. Changes to source
metadata, balances, the day or the run cause a new read, and the old report stays
on screen with its read time. Another person never sees it. The browser does not
persist the report cache. Explicit refresh skips the cache.

The engine also keeps the last good weekly, plan and strategy reports in your
private `data/` folder (`weekly-last-*.json`, `weekly-past-*.json`,
`plan-last.json`, `strategy-last.json`, mode 0600). They stay on this computer.
Delete them at any time; the next visit reads again.

Weekly and Monthly check bank facts automatically using approved records and
current provider reads. You do not need to enter balances or payment status.
Existing permissions still apply. Information an agent reads under those
permissions can reach its model provider. If Cashcast cannot verify a fact,
the affected action stays on hold.

The agent prepares local Reminders and Calendar previews automatically.
Previews do not write to Apple. You must explicitly approve the proposed
sync in chat before either app changes. Only you move money.

### Category review

Categories shows the local names, their child categories and transaction
counts. The running local app also shows dated transactions, signed amounts,
account names and descriptions under the category they belong to. The
category list command excludes those examples. The app keeps them in the
mounted page only. Category origin counts distinguish recorded additions,
possible origins and unknown creators. A local category identifier distinguishes entries with the same
name and type. The page never receives transaction IDs from a pending
category migration. The browser remembers choices to keep a name for that
person and question. Other unpreviewed choices stay in the current tab.
A matching draft restores the choices and requires a fresh preview.

Fix categories stores transaction decisions for the selected person in
this browser. Preview does not update MoneyWiz. The two reviews lock the
same per-person writer plan while they prepare or apply changes. The empty
`moneywiz-plan.lock` file stays beside the profile, outside report data.
The process releases the lock on exit. Applying
tests a copy first, backs up the live store, and verifies the result.

## Exits

Every way data can leave the computer, the consent scope that opens it, and
what goes out.

| Exit | Scope | What leaves | Where it goes |
|---|---|---|---|
| Reports printed to an AI agent | `agent:aggregates` | totals, account and category names, counts; payee groups only as numbers ("Deposits #n", "Payments #n") with their usual amount and last date | the agent's model provider |
| Strategy printed to an AI agent | `agent:strategy` | card routing, targets, balances, room, checklist | the agent's model provider |
| `columns` | `agent:aggregates` | header names, cell shapes (`date`, `num`, text masked to `a`/`9`) | the agent's model provider |
| `first-error` | `agent:raw-row` (1 day) | one raw export row | the agent's model provider |
| Browser actions | `actions:browser` | account pages on screen | the agent's model provider |
| Browser checks (`tasks verdict --source browser`) | `agent:browser-read` (35 days, so one grant a month covers the Sunday runs; `weekly` warns under "Bank site access" a week before it ends) | the finance site pages an agent reads to check a task; statements it downloads go to your private inbox and only the engine parses them; the saved verdict holds pass or fail and a reason with no amounts | the agent's model provider |
| Scripted downloads (`fetch run`) | `actions:site-fetch` (35 days), plus `fetch.scripts` naming the bank | nothing to a model: a script on this Mac signs in with the Chrome already installed (multi-provider `--headed` uses separate temporary contexts in one browser, with no saved login or 1Password token. Other runs use a profile per service under `~/.local/state/cashcast/browser/`), downloads exports into your inbox (staged first in `downloads/` in your data folder, mode 0700; `fetch downloads` shows counts, sizes and times only) and reads balances. The agent sees only fixed words, counts and your own profile ids (never account digits; the digits of an unlinked account go only to the owner-only file `out/link-accounts-<service>.md`, which agents may not read and no run publishes). Passwords are `op://` references read with the 1Password CLI at the fill, only as a read-only service account for one vault of bank logins (token `CASHCAST_FETCH_OP_TOKEN` in `.env`, passed to the script alone); on a stop, `out/fetch-shapes/` keeps a masked outline: tags, roles and input types, and every letter and number in any script masked to `a`/`9`, except the common English UI words on controls that are listed in `VOCAB` in `fetchers/src/shape.ts` (such as `account`, `balance`, `download`, `statement`, `pay`, `welcome`) | the bank's own site, as when you sign in yourself (decision 0018) |
| Owner's Chrome (`fetch.browser = owner`) | `actions:site-fetch`, the setting `fetch.browser = owner`, and the owner's own switch at `chrome://inspect/#remote-debugging` plus Chrome's permission for the session | nothing to a model. While attached, the script can in principle reach every tab of that Chrome, so it is limited by code and by test: it opens one new tab per bank, runs the site script in that tab only, never reads, lists, counts or navigates another tab, prints no URL, title or endpoint, then closes its tab and disconnects. Playwright itself attaches to every tab when it connects; cashcast reads nothing from the others. Pop-ups of a bank tab, and tabs you open from a link in it, are closed with the run. Fixtures, the PDF hook and the close apply to its own tab. On the TD card page it opens one guarded address once, through that page's own Download button, and clicks nothing on an unknown page. It changes no download setting: your own downloads go where they always go. It never types a password or code. Switch remote debugging off after the run | the bank's own site, as when you sign in yourself (decision 0022) |
| API calls | `actions:api` | your token, to the service that issued it | that service (it already holds the data) |
| Crypto prices (`api balances kraken`) | `actions:api` | asset pair names only (for example `XBTCAD`), no key, token or amount | Kraken's public ticker |
| `sync sheets` | `cloud:sheets` | the forecast table | your Google Sheet |
| Live rates (explicit `knowledge refresh`, or when due on explicit `cashcast start`) | none: setting `live.refresh` (on by default) | fixed Bank of Canada series IDs only, plus your IP address and the request time (at most once a day); no amount, account, ticker or name | the Bank of Canada Valet API (decision 0015) |
| Exchange rates for `moneywiz history` (one request per currency the report holds, cached for the day) | `CASHCAST_LIVE=off` or setting `live.refresh` false stops the request (the report then uses the sourced monthly rates) | one series ID `FX<code>CAD` (a three-letter currency code you hold) and the first and last day of the report, plus your IP address and the request time; no amount, account, category or name | the Bank of Canada Valet API |
| Exchange rates for `moneywiz sync` (a dry run or a real one; only when two rows in two currencies look like one move between your accounts and no rate is known yet, cached for the day) | `CASHCAST_LIVE=off` or setting `live.refresh` false stops the request (the report then uses the sourced monthly rates) | one series ID `FX<code>CAD` (a three-letter currency code of those accounts) and the first and last day of those rows, plus your IP address and the request time; no amount, account, category or name | the Bank of Canada Valet API |
| Market data | `net:market-data` | ticker symbols only | the market-data provider (Alpha Vantage); Yahoo Finance chart prices for `moneywiz diagnose` net worth and the enabled investment review |
| `moneywiz sync` | `local:moneywiz` | the export rows MoneyWiz lacks (date, amount, payee text, category), plus corrections | MoneyWiz on this Mac, and its cloud if you turned on MoneyWiz sync |
| `moneywiz edit` | `local:moneywiz`, plus `[moneywiz] writer` and `writer_checksum` | your edits to amounts, categories, payees, memos, opening balances and categories | the MoneyWiz database on this Mac, and its cloud if you turned on MoneyWiz sync |
| `reminders sync` | `local:reminders` | task titles (with amounts) and due dates | Apple Reminders on this Mac, and iCloud if you sync Reminders |
| `calendar sync` | `local:calendar` | dated task titles (with amounts) and dates | Apple Calendar on this Mac, and iCloud if you sync Calendar |
| `sync all` (Notion) | `cloud:notion`, plus `[notion] tasks_database` and your own token | task titles with every amount removed, due dates, the task kind (read, settings, money) and done ticks; never notes, balances or documents | your Notion tasks database (decision 0009) |
| `optimize` | none | nothing: arithmetic on your own targets, cash and holdings | — |
| Relocation, **Sync prices** | owner on the local web app | Fixed public tables, USD/CAD and nine preset places. Only Numbeo receives its API key. No salary, expenses, chosen city or scenario name leaves this Mac. | Statistics Canada, Bank of Canada, Livingcost.org and optionally Numbeo |
| Actions view (`POST /api/actions/NAME`) | the same scopes as the command it runs | nothing new: it runs one CLI command for the owner, with the run's token, JSON only. Terminal-only commands (consent grant, the web app) are refused | — |
| `notion import` | none | nothing: it reads a Notion export file on this computer and makes no network call | — |
| Documents view (`bin/cashcast web`) | none | nothing: the page is served to this computer only, with the run's token. Its Content-Security-Policy blocks loading anything from the internet (images, fonts, scripts) | — |
| Model calls by the app itself | none | nothing: the app calls no model | — |
| Error reporting | none | nothing: errors stay in `logs/` | — |
| README Proof field totals (`cashcast-engine proof field`) | the owner runs it and commits the result | counts only from `logs/events.jsonl` under a salted machine label: runs, errors, run time, tasks closed, MoneyWiz rows added, forecast months scored and missed, the cash-back ratio vs. one card; never amounts or names | `docs/proof/metrics.json` in the repo |
| Usage counts (`engine/src/core/telemetry.rs`, opt-in) | `net:usage-counts`, plus a PostHog key the owner stores (`CASHCAST_POSTHOG_KEY` or Keychain service `cashcast`, account `posthog_key`) | allowlisted fields of `logs/events.jsonl`: event name, time, command, result, error type, section and scope codes, durations and counts, under a random install id; never amounts, balances, payees, service or account names, paths, host or user name. Person profiles and GeoIP off. The start screen asks once, y/n, at a real terminal only (never an agent, a pipe, CI or `DO_NOT_TRACK`; at most 3 times; a no is final); a yes records this consent with `via = "telemetry-ask"`. At most once a day, after a one-line notice. `bin/cashcast telemetry off` or `DO_NOT_TRACK=1` stops it; `telemetry send --dry-run` shows the exact body | PostHog EU (`eu.i.posthog.com`) |

Threat note, loopback debugging port. A `--headed` batch starts Chrome with
`--remote-debugging-port=0`, which opens an unauthenticated DevTools port on
`127.0.0.1` while the batch window is up. Any local process could read the
tab URLs from it, or attach to the signed-in bank sessions. The port closes
with the window, when the batch ends. Do not run untrusted programs during a
batch (decision 0018).

What you type in chat goes to your agent's model provider. Prefer editing
`profile.toml` yourself for numbers you'd rather not type.

## How consent works

- `bin/cashcast consent grant SCOPE` prints what is shared, with whom, and
  until when. You confirm by typing the scope name at a real terminal
  (`/dev/tty`). An agent's shell has no terminal it can type into, so it
  cannot grant itself access.
- Grants expire (1 to 365 days, by scope). `consent revoke` ends one at once.
- You may also edit `consent.toml` by hand.
- When a report is withheld, it is saved to `out/last-<command>.md` for you,
  and the agent sees one line telling you how to share it.
- "Probably an agent" means: an agent environment variable is set, or the
  output is not a terminal. Piping a report to a file therefore withholds
  it too; the full report is in `out/last-<command>.md`.

**Limits.** The gate stops accidental sharing by cooperating agents. It is not
a sandbox against hostile code running as your user. Add these layers too:

- `.claude/settings.json` denies agent reads of `inbox/`, `data/` and `out/`.
- `AGENTS.md` forbids opening those folders.

## Actions on your accounts

- Agents never type passwords or 2FA codes. You sign in, or your password
  manager fills them after you approve.
- `money` actions (transfers, trades, payments, conversions, and anything that
  commits future payments such as autopay or a membership renewal) are never
  done by an agent. `bin/cashcast action` turns them into reminders.
- `settings` actions (payment card, autopay, account type) need your yes in
  chat for that exact change, right before the final click.

The guided investment publisher accepts a local Sunday draft on standard
input. It requires strategy and aggregate consent. It writes a private page
in the user's local Cashcast reports folder with links to the local strategy.
The profile retains the dated actions until the next review replaces them.

## Tests that hold this

- Canary leak tests: every synthetic description carries `CANARY…`, and the
  engine, e2e and strategy tests fail if one reaches any output or file.
- `engine/tests/app_users.rs`, `tests/e2e/us-06-consent.sh`: the gate,
  grants, expiry, and per-user isolation.
- `engine/tests/app_tasks.rs`: every money action is human-only.
- `engine/tests/app_api.rs`: cloud writes and market data need consent; only
  ticker symbols are sent.
