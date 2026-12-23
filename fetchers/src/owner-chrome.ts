// The owner's own running Chrome (decision 0022). Only for `fetch.browser = "owner"`.
//
// The owner turns on "Allow remote debugging for this browser instance" at
// chrome://inspect/#remote-debugging. Chrome then writes DevToolsActivePort in
// its user data directory (port, then the browser WebSocket path). This module
// reads that file, attaches over CDP and opens ONE NEW TAB per bank in the
// owner's default context, where the bank already trusts the device.
//
// Hard limits, each tested in test/owner-chrome.test.ts:
//  - It never calls `pages()` on the owner's context, never lists, reads or
//    navigates a tab it did not open. The only new tabs it follows are popups
//    that its own tab opened (site.ts); it closes its tabs on SIGINT and SIGTERM.
//  - Fixtures, the blob hook and the close apply to the one tab (site.ts, scope "tab").
//  - It never prints an endpoint: the WebSocket path is a secret for the session.
//  - It disconnects at the end and leaves Chrome and every other tab open.
import { mkdir, readFile } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
import { chromium, type Browser, type Page } from "playwright-core";
import { closeSoon, type Options, type Result, runContext, say, type Site } from "./site.ts";

type OwnerOptions = Pick<Options, "inbox" | "balances" | "today" | "monthly" | "fixtures" |
  "shapeDir" | "stageDir" | "waitMs" | "stepMs"> & { attachWaitMs?: number };

/** The user data directory of the owner's Chrome (macOS stable). The env
 * override is for a Chrome channel other than stable and for tests. */
export function ownerChromeDir(env: NodeJS.ProcessEnv = process.env): string {
  return env.CASHCAST_OWNER_CHROME_DIR || join(homedir(), "Library/Application Support/Google/Chrome");
}

/** The WebSocket endpoint from DevToolsActivePort, or undefined when Chrome is
 * not accepting a connection. Loopback only: the file's port, never a host. */
export async function ownerEndpoint(dir: string): Promise<string | undefined> {
  let text: string;
  try {
    text = await readFile(join(dir, "DevToolsActivePort"), "utf8");
  } catch {
    return undefined;
  }
  const [portLine, pathLine] = text.trim().split("\n");
  const port = Number.parseInt(portLine ?? "", 10);
  const path = (pathLine ?? "").trim();
  if (!(port > 0 && port < 65536) || !/^\/devtools\/browser\/[\w-]+$/.test(path)) return undefined;
  return `ws://127.0.0.1:${port}${path}`;
}

/** Tries `attempt` until it works, for up to `totalMs`. Each attempt gets all the
 * time that is left: a dropped request would leave a dead prompt on the screen, and
 * a click on it does nothing. Only a refusal is tried again, after `gapMs`. Prints
 * the prompt line once, when the first attempt fails or takes longer than `tellMs`. */
export async function attachWithRetry<T>(
  attempt: (leftMs: number) => Promise<T>,
  o: { totalMs: number; gapMs: number; tellMs?: number; onPrompt: () => void },
): Promise<T | undefined> {
  const end = Date.now() + o.totalMs;
  let told = false;
  const tell = () => { if (!told) { told = true; o.onPrompt(); } };
  const timer = setTimeout(tell, o.tellMs ?? 2_000);
  try {
    for (;;) {
      try {
        return await attempt(Math.max(1, end - Date.now()));
      } catch {
        tell();
      }
      if (Date.now() + o.gapMs > end) return undefined;
      await new Promise(r => setTimeout(r, o.gapMs));
    }
  } finally {
    clearTimeout(timer);
  }
}

/** The tabs of one run. A tab is counted the moment Chrome hands it over, and
 * one that arrives after `stop` is closed at once: no signal can leave it open. */
export function ownTabs(newPage: () => Promise<Page>, hangMs = 3000) {
  const all = new Set<Page>();
  const opening = new Set<Promise<unknown>>();
  let stopping = false;
  return {
    all,
    open(): Promise<Page> {
      if (stopping) return Promise.reject(new Error("stopping"));
      const tab = newPage().then(async (page) => {
        all.add(page);
        if (!stopping) return page;
        await page.close().catch(() => {});
        all.delete(page);
        throw new Error("stopping");
      });
      opening.add(tab.catch(() => {}));
      return tab;
    },
    async stop() {
      stopping = true;
      // A tab Chrome never hands over must not use up the engine's 5 s.
      let timer: NodeJS.Timeout | undefined;
      await Promise.race([Promise.all(opening), new Promise((r) => { timer = setTimeout(r, hangMs); })]);
      clearTimeout(timer);
      await Promise.all([...all].map((page) => closeSoon(page, hangMs)));
    },
  };
}

function blocked(service: string): Result {
  return { service, status: "stopped", step: "start", reason: "blocked", files: [], balances: 0 };
}

export async function runOwnerBatch(sites: Site[], opts: OwnerOptions, emit: (result: Result) => void) {
  let browser: Browser | undefined;
  try {
    await mkdir(opts.balances, { recursive: true, mode: 0o700 });
    const dir = ownerChromeDir();
    if (!(await ownerEndpoint(dir))) {
      say("owner-chrome", "Chrome is not accepting a connection. Turn on remote debugging in chrome://inspect/#remote-debugging, then run again.", !opts.fixtures);
      for (const site of sites) emit(blocked(site.id));
      return;
    }
    // One connection for the whole run. A refusal or an unanswered prompt is retried.
    // `noDefaults`: Playwright's own settings would move the owner's downloads.
    browser = await attachWithRetry(async (leftMs) => {
      const endpoint = await ownerEndpoint(dir);
      if (!endpoint) throw new Error("no endpoint");
      return chromium.connectOverCDP(endpoint, { timeout: leftMs, noDefaults: true });
    }, { totalMs: opts.attachWaitMs ?? 180_000, gapMs: 5_000, onPrompt: () => say("owner-chrome", "Click Allow in Chrome.", !opts.fixtures) });
    if (!browser) {
      say("owner-chrome", "Chrome did not allow the connection in time. Click Allow in Chrome, then run again.", !opts.fixtures);
      for (const site of sites) emit(blocked(site.id));
      return;
    }
  } catch {
    for (const site of sites) emit(blocked(site.id));
    return;
  }
  // The default context is the owner's signed-in browser. Its pages are never read.
  const ctx = browser.contexts()[0];
  if (!ctx) {
    for (const site of sites) emit(blocked(site.id));
    await browser.close().catch(() => {});
    return;
  }
  // Ctrl-C or the engine's time limit: close only this run's tabs, then disconnect.
  const tabs = ownTabs(() => ctx.newPage());
  let stopping = false;
  const stop = (signal: NodeJS.Signals) => {
    // A second Ctrl-C must not cut the clean-up short: the handler stays on.
    if (stopping) return;
    stopping = true;
    void tabs.stop()
      .then(() => browser.close().catch(() => {}))
      .then(() => process.exit(signal === "SIGINT" ? 130 : 143));
  };
  process.on("SIGINT", stop);
  process.on("SIGTERM", stop);
  let notified = false;
  const onWait = () => {
    if (notified) return;
    notified = true;
    say("batch", "Finish signing in directly in each new Chrome tab cashcast opened.", !opts.fixtures);
  };
  try {
    await Promise.all(sites.map(async site => {
      const result = await runContext(site, {
        ...opts, service: site.id, headed: true, onWait, tabs: tabs.all, openTab: tabs.open,
        balances: join(opts.balances, `${site.id}-balances.json`),
      }, async () => ctx, undefined, "tab").catch(() => blocked(site.id));
      emit(result);
    }));
  } finally {
    // For an attached browser, close() only drops the connection.
    await closeSoon(browser);
  }
}
