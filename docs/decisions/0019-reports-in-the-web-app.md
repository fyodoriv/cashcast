# 19. The weekly report and the strategy are views of the local web app

- **Status**: accepted

## Context

The Sunday weekly wrote one hand-assembled HTML file
(`reports/<user>/sunday.html`). The strategy wrote HTML and Markdown under
`out/`. An agent re-typed numbers into the Sunday page each week, so the page
could say "done" while the data said otherwise. The owner asked for these
reports to be rendered by the local app from engine data, so the files go away.

## Decision

- `GET /api/weekly` and `GET /api/strategy` (`engine/src/web_reports.rs`)
  return the report as data. The Weekly and Strategy views render it
  (`#/weekly`, `#/strategy`). Both sit behind the web app's loopback host and
  token check. Nothing is uploaded and no page loads anything from the
  internet (the CSP in `web.rs`).
- Numbers are read when the page opens. Text the agent writes each week lives
  in the private profile: `[[weekly_notes]]` (new), and the
  `[investment_strategy]` keys the weekly already sets.
- The first block of the Weekly view is the weekly sync status, computed from
  the engine (`weekly --status` prints the same object). "Finished" needs every
  check to pass. A value that cannot be read is "unknown", never "pass".
- The weekly prints the link to the view and writes no new standalone file.
  The setting `weekly.standalone_file` is off by default. Files written
  earlier stay on disk untouched, as the fallback for one week. Setting it
  on restores the old behaviour.
- The status reads MoneyWiz in process (the library calls behind `moneywiz sync
  --dry-run`, the coverage and `moneywiz history --check`), never through the
  web-only commands, so `weekly --status` and the page agree with no token.
  The CLI never borrows the running app's token. The one read that needs the
  engine program (the transfer plan) runs only when the web app passes its own
  token; `run_engine` without one returns "owner token needed" and sets no
  `CASHCAST_OWNER_UI`.
  Coverage is the "Coverage since DAY" line of `moneywiz coverage`: pass at 99 % or more with 0 bank rows missing. Category decisions are the number the Fix categories header shows. The
  statistics check counts items, not rows. The five-day check lists the same
  accounts as the investment plan's account table; an account with no dated
  read is open with its cause.
- The Today section holds the transfer plan as a table (from, to, amount, by
  when, why). MoneyWiz shows each account against its bank and a count line
  that links to Fix categories (the same number as the status check).
- Slow engine reads (the Bank sync view, budgets, category check, transfers)
  are kept for 120 seconds in one process-scope cache, keyed by person,
  arguments, day and engine build. The Refresh button clears it and reads
  again. A failed read is never kept. A successful stage of Fix categories and
  a successful action both clear it, so the next read sees the new state.
- The Fix categories read is slower (about 17 s on real data). Most of it is
  reading the PDF statements (`pdftotext`, several times per file), not the
  coverage matching, and `check` itself takes 27 ms. So the web route runs the
  read in the web process, where `pdf::text_of` keeps each PDF's text by path,
  size and modification time (process scope, memory only, never on disk), and
  `bin/cashcast web` starts the read for the default person at launch. The
  result lives in the same cache for up to an hour under a longer key: person,
  day, engine build, MoneyWiz database and write-ahead file times, the inbox's
  file names, sizes and times, and the config file. A change to any of them
  reads again, and only a changed PDF is extracted again.
- The Weekly status needed three full reads (sync view, coverage, category
  check), each loading the exports and rebuilding the coverage: 43 s cold on
  real data. They now share one exports load and one coverage build
  (`shared_reads`, process scope, memory only, one entry each, keyed like the
  Fix categories read), the PDFs are read up to eight at a time
  (`pdf::prefetch_text`), the reads run at the same time (`status::prewarm`),
  and each stays kept for an hour under the input-stamped key. `bin/cashcast
  web` warms them at launch. `GET /api/weekly-status` returns the status table
  alone, so the Weekly view paints it before the rest of the report. Every
  number is the same as the old path (tests compare kept and rebuilt reads).
- The MoneyWiz database is copied and read once per request, not once per
  check: the sync view, the coverage, the category check and the budgets share
  one `Store` (and the budgets list) in `shared_reads`. Two requests that start
  together wait for the first read.
- The last good report of each view is kept on disk in the person's `data/`
  folder, mode 0600, written to a temporary file and renamed
  (`web_reports::cache`): `weekly-last-WEEK.json` (live), `weekly-past-WEEK.json`
  (saved weeks), `plan-last.json` and `strategy-last.json`. Each file names its
  person, read time and the key of its inputs (the data files, the config,
  consent, profile, the knowledge and connector files, the last live rates,
  MoneyWiz file times, the day and the engine build). After an action or a
  category pick in the web app, `data/web-changed` marks that person's copies
  as older. A file
  that does not parse or names another person is ignored. A failed read never
  replaces a good copy.
- A read with unchanged inputs returns the kept copy with its `readAt` time and
  runs no engine read. A changed input or `refresh=1` (the Refresh button only)
  drops the caches and reads again. Requests that arrive together share one read.
- `GET /api/weekly-kept`, `/api/plan-kept` and `/api/strategy-kept` answer from
  those files alone, so a view shows data at once, under "Read at HH:MM", and
  swaps in the new report in place (stale while revalidate, RFC 5861). A kept
  weekly copy carries no automatic actions, monthly payments, card reviews or
  sync preview: only a live read carries those. `numbersAsOf` stays the read
  day. With no report for this week yet, the newest older week stands in.
- `GET /api/weekly-text` returns the profile's text parts (today, rest of the
  week, changes, improvements) with no slow read.

## Consequences

- An agent no longer assembles the Sunday HTML. It writes short notes.
- Past weeks keep their notes and the numbers stored when their run started
  (`data/weekly-baseline.json` keeps the last 12 weeks). The view says "Live
  numbers are not kept for past weeks" and shows no live number for them.
- A later change deletes the standalone file path and its setting.
