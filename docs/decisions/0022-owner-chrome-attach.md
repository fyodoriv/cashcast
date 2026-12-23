# 22. Scripts may drive the owner's own Chrome, one new tab per bank

- **Status**: proposed (route B of three; the owner decides, 2026-12-21)
- **Date**: 2026-12-21
- **Hard to undo**: it changes which browser the download scripts drive.

## Context

On 2026-12-21 the cashcast sign-in window (plain Chrome, a kept profile
started by code with a debugging port) showed an error page for TD, CIBC,
Scotiabank and PayPal during or after sign-in. The same banks work in the
owner's normal Chrome, where the device is trusted and 1Password is
installed. The owner refuses manual downloads.

What Chrome supports (read 2026-12-21, Chrome 159.0.8154.112 on this Mac):

- Since Chrome 136, `--remote-debugging-port` is ignored for the default
  user data directory ([Chrome blog](https://developer.chrome.com/blog/remote-debugging-port)).
  A tool cannot restart the owner's Chrome with that flag.
- Since Chrome 144, the person can switch on "Allow remote debugging for
  this browser instance" at `chrome://inspect/#remote-debugging`
  ([auto connect](https://developer.chrome.com/docs/devtools/agents/use-cases/auto-connect)).
  Chrome then asks permission for each session. It is off by default and
  only the person can switch it on.
- `playwright-core` 1.65.1 reads `DevToolsActivePort` from the user data
  directory and attaches over CDP (`resolveChannelEndpoint` in
  `lib/coreBundle.js`). An earlier report said `connectOverCDP` timed out
  on this mode ([playwright #40027](https://github.com/microsoft/playwright/issues/40027),
  closed 2026-04-07 without a root cause).

Not confirmed by any source: whether a non-MCP client gets the same
permission dialog or a banner, and whether 1.65.1 attaches to the real
chrome://inspect mode (only to a stand-in with a debugging port). The owner's
live proof settles both.

## Decision

1. New setting `fetch.browser` = `own` (default, today's behavior) or
   `owner`. `owner` is opt-in and never the default.
2. With `owner`, `fetch run` runs as one batch (`cli.ts batch ... --owner-chrome`).
   `fetchers/src/owner-chrome.ts` reads `DevToolsActivePort`, attaches, and
   opens one new tab per bank in the owner's default browser context. It runs
   the site script in that tab, saves the download into the inbox as usual,
   closes its tab and disconnects. Chrome stays open.
3. The script never reads, lists, counts or navigates a tab it did not open.
   It follows only pop-ups of its own tab and closes them with the run. A tab
   you open from a link in a bank tab of the run counts as one of them: it is
   closed at the end too. Playwright itself attaches to every tab of the browser
   when it connects; cashcast reads nothing from the others. Ctrl-C (also twice)
   or the engine's time limit (TERM, then KILL) closes the run's tabs, and no tab
   opens once the stop began. Fixtures, the PDF hook and the close are attached
   to its own tab, never to the context (`runContext`, scope `tab`).
4. It never types a password or code and never solves a CAPTCHA; the owner
   signs in (or 1Password fills) in the tab. Passwords stay `op://` references.
   The run detects a finished sign-in itself: attached to its own tab, it
   waits (`--wait-seconds`) until the bank's signed-in page shows, then goes
   on. No step needs a chat message such as "signed in". Test:
   `owner mode notices a finished sign-in on its own tab...`.
5. The run's own tab never opens a page that moves money, whoever asks for it.
   Each bank has a list (`MONEY_PAGES`: transfer, payment, bill and move-money
   paths; TD also the transfer form seen 2026-12-21). The list is our own
   guess at likely paths, not addresses seen on the banks. It is a second line
   behind clicking the right link; TD clicks only the account-name link.
   - One exception, the owner's yes: the TD card page's own Download button
     opens the transfer form's address. `Session.onePass` admits that address
     once: armed just before the script clicks that one button, only from the
     card page, only for the top page of its own tab. It is dropped as soon as
     it is used, a file arrives or the known dialog shows, always before a choice
     in a dialog, and after an error. The dialog's own Download loads the same
     address (live run of 2026-12-23; the owner said yes to that button the same
     day). The pass is armed again for that one click, only when the run has not
     used it and no sign of a payment form shows. Every other money address stays blocked.
     What the page holds is **not known yet**. The script accepts only a file
     that starts, or the period and format dialog it already knows. On anything
     else, or any sign of a payment form, it clicks nothing, names the gap,
     saves a masked outline
     (one file per step, after the page settles, frames included), goes back to My Accounts and keeps the other files.
   - `route` stops the first address. A redirect hop is dropped over CDP
     before it is sent (`fetchers/src/money-guard.ts`): a test counts 0
     requests at the server for top, frame, pop-up and service-worker paths.
   - The tab skips service workers, and pop-ups load in the same tab: a new
     window's first load would start before any guard.
   - A control whose text, label or address names money is never clicked
     (`namesMoney`). A `#` or history move to a money address stops the bank.
   - Each stop keeps its own cause in the report: `money-word`, `money-page` or
     `in-downloads`, each with one fixed sentence.
   - Not covered: background requests (banks load lists with those). A move
     inside one page is stopped after it happened, not before. A frame from
     another site gets its guard after its first page: later loads inside it
     have a short unguarded moment, where only the first address is checked.
   A browser network error page stops at once at `site not reachable`.
6. It prints no endpoint, no tab title, no URL. Only the fixed status line.
7. Chrome's own consent stays the gate: the owner switches remote debugging on
   and allows each session. cashcast cannot switch it on.
8. No browser-wide download setting changes (`noDefaults` on the attach).
   With Playwright's defaults, files you saved during a run went to a temporary
   folder and were deleted at disconnect (measured on a local Chrome). The run
   reads its own files inside its own tab (`fetchers/src/tab-downloads.ts`), so
   none of them should land in your download folder. If Chrome saves one by
   itself anyway, the bank stops with "may be in your Downloads folder".
   Both browser modes stage files in `downloads/` in your private data folder,
   next to `inbox/` (folders 0700, files 0600, one subfolder per bank run).
   Finished files move to the inbox. A run removes its own subfolder; the next
   run removes only subfolders of runs that are gone. Playwright and Chrome can
   keep their own short-lived copy until the browser closes.
   `bin/cashcast fetch downloads` reports per bank what was saved, left over, or
   saved by Chrome itself: counts, sizes and times, never a name or content.

## Consequences

- Banks see the owner's real, trusted browser: the sign-in errors should go.
- While remote debugging is on, any local program can ask to attach; Chrome
  asks the owner each time. The owner switches it off after the run
  (`docs/privacy.md`, "Owner's Chrome").
- Tab groups cannot be made over CDP; tabs open in the owner's window.
- The default `own` mode and its tests stay unchanged.
- Rejected: restarting Chrome with `--remote-debugging-port` on the default
  directory (ignored since Chrome 136); a browser extension (new install, wider
  reach than one tab).
