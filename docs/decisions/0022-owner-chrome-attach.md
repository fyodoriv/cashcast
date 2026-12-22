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
3. The script never reads, lists, counts or navigates a tab it did not open
   and never listens for new tabs in the browser. It follows only popups that
   its own tab opened, and closes them with the run. Ctrl-C or the engine's time
   limit (TERM, then KILL) closes the run's tabs. Fixtures, the PDF hook and the close are
   attached to its own tab, never to the context (`runContext`, scope `tab`).
4. It never types a password or code and never solves a CAPTCHA; the owner
   signs in (or 1Password fills) in the tab. Passwords stay `op://` references.
   The run detects a finished sign-in itself: attached to its own tab, it
   waits (`--wait-seconds`) until the bank's signed-in page shows, then goes
   on. No step needs a chat message such as "signed in". Test:
   `owner mode notices a finished sign-in on its own tab...`.
5. The run's own tab never opens a known page that moves money, whoever asks
   for it, the bank's page included: an empty 204 keeps the current page
   (`Site.moneyPages`: TD a transfer form seen 2026-12-21; PayPal its send and
   transfer pages; no CIBC or Scotiabank address is known yet). The guard is a
   second line behind choosing the right button. It covers page loads in the
   tab, its frames and its popups, not background requests (banks load lists
   with those). A popup's first load can precede the guard, so that popup is
   closed. A browser network error page stops at once at `site not reachable`.
6. It prints no endpoint, no tab title, no URL. Only the fixed status line.
7. Chrome's own consent stays the gate: the owner switches remote debugging on
   and allows each session. cashcast cannot switch it on.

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
