// Real Chrome for attended sign-ins (owner rule: banks looped the person
// through CAPTCHA because Playwright's launch flags and an attached DevTools
// session look like automation).
// Lifecycle: `launchRealChrome` starts Chrome as a plain process in the kept
// profile. Nothing attaches while the person signs in: `waitForSignedIn` reads
// only the tab list (`/json/list`) and compares each URL in code. A URL is never
// printed or logged. `attachToTab` connects Playwright after that, once.
import { spawn, type ChildProcess } from "node:child_process";
import { readdir, readFile, rm } from "node:fs/promises";
import { join } from "node:path";
import { chromium, type Browser, type BrowserContext, type Page } from "playwright-core";

export const CHROME_APP = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";

/** Signed-in URL signal per service. A service with no entry has only a
 * page-content signal and keeps the old path: attach, then look at the page.
 * Add an entry only after seeing the real signed-in URL. */
export const SIGNED_IN_URL: Record<string, RegExp> = {
  wealthsimple: /^https:\/\/my\.wealthsimple\.com\/app\/(?!login)/,
  paypal: /^https:\/\/www\.paypal\.com\/myaccount\//,
  // Seen 2026-12-21: TD My Accounts is easyweb.td.com/ui/ew/..., its sign-in is authentication.td.com.
  td: /^https:\/\/easyweb\.td\.com\/ui\/ew\//,
};

/** The argument list. The three "backgrounding" flags matter: without them
 * Chrome 159 never answers a DevTools attach while a second tab sits in the
 * background, and `connectOverCDP` times out (seen 2026-12-21). No `--enable-automation`, no `--disable-extensions`,
 * no `--headless`: this is the person's own Chrome window and extensions. */
export function chromeArgv(opts: { profile: string; urls: string[] }): string[] {
  return [
    `--user-data-dir=${opts.profile}`,
    "--remote-debugging-port=0",
    "--use-mock-keychain",
    "--password-store=basic",
    "--no-first-run",
    "--disable-renderer-backgrounding", "--disable-background-timer-throttling", "--disable-backgrounding-occluded-windows",
    "--no-default-browser-check",
    // No URL: an empty page. The batch opens its tabs later, one by one.
    ...(opts.urls.length ? opts.urls : ["about:blank"]),
  ];
}

export interface RealChrome {
  port: number;
  /** True when a Chrome already running in the profile was reused. */
  reused?: boolean;
  /** Closes Chrome cleanly so the profile is not left locked. */
  close: () => Promise<void>;
}

const sleep = (ms: number) => new Promise(r => setTimeout(r, ms));

/** Starts Chrome and reads its debugging port from the profile. */
export async function launchRealChrome(opts: {
  profile: string;
  urls: string[];
  executable?: string;
  timeoutMs?: number;
  /** The window outlives this process (a hand-off to the person). */
  detach?: boolean;
}): Promise<RealChrome> {
  const portFile = join(opts.profile, "DevToolsActivePort");
  // One window rule: a Chrome already running in this profile is reused.
  const running = Number((await readFile(portFile, "utf8").catch(() => "")).split("\n")[0]);
  if (Number.isInteger(running) && running > 0 &&
      await fetch(`http://127.0.0.1:${running}/json/version`).then(r => r.ok, () => false)) {
    return { port: running, reused: true, close: async () => {} };
  }
  await rm(portFile, { force: true });
  const child: ChildProcess = spawn(opts.executable ?? CHROME_APP, chromeArgv(opts), {
    stdio: "ignore",
    detached: !!opts.detach,
  });
  if (opts.detach) child.unref();
  let exited = false;
  child.once("exit", () => { exited = true; });
  child.once("error", () => { exited = true; });
  const deadline = Date.now() + (opts.timeoutMs ?? 30_000);
  let port = 0;
  while (Date.now() < deadline && !exited) {
    const text = await readFile(portFile, "utf8").catch(() => "");
    const n = Number(text.split("\n")[0]);
    if (Number.isInteger(n) && n > 0) { port = n; break; }
    await sleep(200);
  }
  if (!port) {
    // An exit here usually means this profile is open in another Chrome.
    if (!exited) child.kill("SIGTERM");
    throw new Error("Chrome did not start");
  }
  return {
    port,
    close: async () => {
      if (exited) return;
      const gone = new Promise<void>(r => child.once("exit", () => r()));
      // CDP Browser.close is a clean quit; a signal is the fallback.
      const closed = await closeOverCdp(port).catch(() => false);
      if (!closed) child.kill("SIGTERM");
      await Promise.race([gone, sleep(10_000)]);
      if (!exited) child.kill("SIGKILL");
    },
  };
}

/** The 1Password extension's Chrome Web Store id. */
export const PASSWORDS_ID = "aeblfdkhhhdcdjpifhhbdiojplfjncoa";

/** True when the password manager extension is installed in the profile.
 * Reads only the folder name; nothing inside it. */
export async function passwordManagerInstalled(profile: string): Promise<boolean> {
  return (await readdir(join(profile, "Default", "Extensions", PASSWORDS_ID)).catch(() => [])).length > 0;
}

/** Sends Browser.close on a short-lived socket (no Playwright session). */
async function closeOverCdp(port: number): Promise<boolean> {
  const res = await fetch(`http://127.0.0.1:${port}/json/version`);
  const url = ((await res.json()) as { webSocketDebuggerUrl?: string }).webSocketDebuggerUrl;
  if (!url) return false;
  const ws = new WebSocket(url);
  await new Promise<void>((resolve, reject) => {
    ws.onopen = () => { ws.send(JSON.stringify({ id: 1, method: "Browser.close" })); resolve(); };
    ws.onerror = () => reject(new Error("socket"));
  });
  return true;
}

/** Tab URLs only, from Chrome's HTTP endpoint. No DevTools session starts. */
export async function tabUrls(port: number): Promise<string[]> {
  const res = await fetch(`http://127.0.0.1:${port}/json/list`);
  const tabs = (await res.json()) as { type?: string; url?: string }[];
  return tabs.filter(t => t.type === "page" && typeof t.url === "string").map(t => t.url!);
}

/** Resolves "in" once any tab's URL matches; "timeout" at the deadline.
 * Reads the tab list only, and never reports a URL. */
export async function waitForSignedIn(opts: {
  port: number;
  pattern: RegExp;
  timeoutMs: number;
  pollMs?: number;
}): Promise<"in" | "timeout"> {
  const deadline = Date.now() + opts.timeoutMs;
  for (;;) {
    const urls = await tabUrls(opts.port).catch(() => []);
    if (urls.some(u => opts.pattern.test(u))) return "in";
    if (Date.now() >= deadline) return "timeout";
    await sleep(opts.pollMs ?? 1500);
  }
}

/** The one place Playwright joins a running Chrome. `pick` chooses the tab by
 * its URL (the first tab when absent). Call `browser.close()` to disconnect;
 * over a CDP connection it does not quit Chrome. */
export async function attachToTab(
  port: number,
  pick?: (url: string) => boolean,
): Promise<{ browser: Browser; page: Page; context: BrowserContext }> {
  const browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
  const ctx = browser.contexts()[0];
  const pages = ctx?.pages() ?? [];
  const page = (pick && pages.find(p => pick(p.url()))) || (pick ? undefined : pages[0]);
  if (!ctx || !page) {
    await browser.close().catch(() => {});
    throw new Error("no tab");
  }
  return { browser, page, context: ctx };
}

/** Tab ids and URLs from Chrome's HTTP endpoint. Never attaches. */
async function tabList(port: number): Promise<{ id: string; url: string }[]> {
  const res = await fetch(`http://127.0.0.1:${port}/json/list`);
  const tabs = (await res.json()) as { id?: string; type?: string; url?: string }[];
  return tabs.filter(t => t.type === "page" && t.id && typeof t.url === "string")
    .map(t => ({ id: t.id!, url: t.url! }))
    // The browser's own pages are not sign-in tabs.
    .filter(t => !/^(chrome|chrome-extension|devtools|about):/.test(t.url));
}

/** A tab with no explicit signed-in URL counts as ready only after it stayed
 * unchanged this long: sign-in flows move through code pages, and one URL
 * change followed by a few quiet seconds is the person typing a code. */
export const DEFAULT_STABLE_MS = 30_000;

/** How long a service may still wait for the person after the batch attached.
 * A tab that reached the deadline already waited the full limit. */
export function remainingWaitMs(via: "ready" | "deadline" | string, waitMs: number, stepMs: number): number {
  return via === "deadline" ? stepMs : waitMs;
}

export interface ReadyOptions {
  port: number;
  /** Explicit signed-in URLs (override). A tab that matches one is ready. */
  patterns?: RegExp[];
  timeoutMs: number;
  /** A tab's sign-in URL is the one it shows this long after it appeared. */
  settleMs?: number;
  /** A tab with no explicit pattern that left its sign-in URL is ready after
   * this long unchanged (default DEFAULT_STABLE_MS). */
  stableMs?: number;
  pollMs?: number;
  /** Only these tabs count (the ones the batch opened). Others are ignored. */
  ids?: string[];
}

/** Waits until every tab looks signed in, from tab URLs alone: either it
 * matches an explicit pattern, or it left the URL it settled on after load
 * and stayed unchanged for `stableMs`. Returns "ready" or, at the deadline,
 * "timeout". Nothing attaches and no URL is reported. */
export async function waitForAllReady(opts: ReadyOptions): Promise<"ready" | "timeout"> {
  const settleMs = opts.settleMs ?? 10_000;
  const stableMs = opts.stableMs ?? DEFAULT_STABLE_MS;
  const deadline = Date.now() + opts.timeoutMs;
  const tabs = new Map<string, { first: number; base?: string; left: boolean; url: string; changed: number }>();
  for (;;) {
    const now = Date.now();
    const all0 = await tabList(opts.port).catch(() => undefined);
    const list = all0 && opts.ids ? all0.filter(t => opts.ids!.includes(t.id)) : all0;
    if (list) {
      const live = new Set(list.map(t => t.id));
      for (const id of [...tabs.keys()]) if (!live.has(id)) tabs.delete(id);
      for (const t of list) {
        let s = tabs.get(t.id);
        if (!s) tabs.set(t.id, s = { first: now, left: false, url: t.url, changed: now });
        if (t.url !== s.url) { s.url = t.url; s.changed = now; }
        if (s.base === undefined && now - s.first >= settleMs) s.base = t.url;
        else if (s.base !== undefined && t.url !== s.base) s.left = true;
      }
      const all = [...tabs.values()];
      const ready = all.length > 0 && all.every(s =>
        (opts.patterns ?? []).some(p => p.test(s.url)) || (s.left && now - s.changed >= stableMs));
      if (ready) return "ready";
    }
    if (now >= deadline) return "timeout";
    await sleep(opts.pollMs ?? 1000);
  }
}

/** Waits until every tab is ready or the deadline passes, then calls `attach`
 * exactly once. This is the only gate to the one CDP connection per batch. */
export async function attachWhenReady<T>(
  opts: ReadyOptions & { attach: () => Promise<T> },
): Promise<{ via: "ready" | "deadline"; value: T }> {
  const seen = await waitForAllReady(opts);
  return { via: seen === "ready" ? "ready" : "deadline", value: await opts.attach() };
}

/** The batch's one Playwright connection. Call `browser.close()` to
 * disconnect; over a CDP connection it does not quit Chrome. */
export async function connectBrowser(port: number): Promise<{ browser: Browser; context: BrowserContext }> {
  const browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
  const context = browser.contexts()[0];
  if (!context) {
    await browser.close().catch(() => {});
    throw new Error("no window");
  }
  return { browser, context };
}

/** Gives each service its own tab: explicit pattern first, then the tab on
 * the service's own host, then a tab nobody else owns (a sign-in redirect). */
export function assignTabs(
  urls: string[],
  sites: { id: string; start: string; pattern?: RegExp }[],
): (number | undefined)[] {
  const host = (u: string) => { try { return new URL(u).hostname; } catch { return ""; } };
  const taken = new Set<number>();
  const out: (number | undefined)[] = sites.map(() => undefined);
  const claim = (i: number, pred: (u: string) => boolean) => {
    const at = urls.findIndex((u, n) => !taken.has(n) && pred(u));
    if (at >= 0) { taken.add(at); out[i] = at; }
  };
  sites.forEach((s, i) => { if (s.pattern) claim(i, u => s.pattern!.test(u)); });
  sites.forEach((s, i) => { if (out[i] === undefined) claim(i, u => host(u) === host(s.start)); });
  sites.forEach((s, i) => {
    if (out[i] === undefined) claim(i, u => !sites.some(o => o !== s && host(u) === host(o.start)));
  });
  return out;
}

/** Opens one tab through Chrome's HTTP endpoint (no DevTools session). */
export async function openTab(port: number, url: string): Promise<string> {
  const res = await fetch(`http://127.0.0.1:${port}/json/new?${url}`, { method: "PUT" });
  const tab = (await res.json()) as { id?: string };
  if (!tab.id) throw new Error("no tab");
  return tab.id;
}

/** Runs `setup` (the short enable connection) while Chrome shows only an empty
 * page, then opens each URL as a tab and returns their ids. No bank URL is
 * requested before `setup` ends, and no connection stays open afterwards. */
export async function openTabsAfterSetup(opts: {
  port: number;
  urls: string[];
  setup: () => Promise<void>;
}): Promise<string[]> {
  await opts.setup();
  const blank = (await tabList(opts.port).catch(() => [])).filter(t => t.url === "about:blank");
  const ids: string[] = [];
  // A tab already open on the same site is reused: a second run adds no tab.
  const site = (u: string) => { try { return new URL(u).hostname.split(".").slice(-2).join("."); } catch { return ""; } };
  const open = (await tabList(opts.port).catch(() => [])).filter(t => t.url !== "about:blank");
  for (const url of opts.urls) {
    const same = open.find(t => site(t.url) === site(url) && !ids.includes(t.id));
    ids.push(same ? same.id : await openTab(opts.port, url));
  }
  for (const b of blank) await fetch(`http://127.0.0.1:${opts.port}/json/close/${b.id}`).catch(() => {});
  return ids;
}

/** Current URLs of the given tabs (HTTP only). */
export async function urlsOf(port: number, ids: string[]): Promise<string[]> {
  return (await tabList(port)).filter(t => ids.includes(t.id)).map(t => t.url);
}

/** Playwright pages that match the batch's own tabs by URL; a stray tab
 * is left out. Each URL is used once. */
export function ownPages<T extends { url(): string }>(pages: T[], urls: string[]): T[] {
  const left = [...urls];
  return pages.filter(p => {
    const at = left.indexOf(p.url());
    if (at < 0) return false;
    left.splice(at, 1);
    return true;
  });
}
