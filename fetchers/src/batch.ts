// One attended invocation owns the browser. Each provider owns a temporary
// context, with no shared cookies, password references or saved profiles.
import { mkdir } from "node:fs/promises";
import { join } from "node:path";
import { chromium, type Browser } from "playwright-core";
import { assignTabs, connectBrowser, handOver, launchSignInChrome, ownPages, openTab, passwordManagerInstalled, runningPort, SIGNED_IN_URL, tabList, urlsOf } from "./real-chrome.ts";
import { LABELS, serveLauncher } from "./signin-launcher.ts";
import { allowDownloads, type Options, prepareContext, type Result, runContext, say, type Site } from "./site.ts";
import { chmod } from "node:fs/promises";

type BatchOptions = Pick<Options, "inbox" | "balances" | "today" | "monthly" | "fixtures" |
  "shapeDir" | "waitMs" | "stepMs" | "chrome"> & { profile?: string };

/** One window, in the kept profile (it holds the person's password manager).
 * Sign-in happens in a Chrome with no debugging port and nothing attached: a
 * port makes Chrome report `navigator.webdriver` to every page. The window
 * opens on a local start page; the person clicks one bank at a time, signs in,
 * then clicks Done. Chrome then quits cleanly and starts again in the same
 * profile with a port and the same tabs (session cookies kept), and one
 * connection runs every provider. The window stays open when the batch ends
 * (sessions and the password manager stay usable). */
async function runReal(sites: Site[], opts: BatchOptions & { profile: string }, emit: (result: Result) => void) {
  const launcher = await serveLauncher(sites.map(s => ({ id: s.id, label: LABELS[s.id] ?? s.id, start: s.start })))
    .catch(() => undefined);
  let connection: Awaited<ReturnType<typeof connectBrowser>> | undefined;
  try {
    if (!launcher) throw new Error("no start page");
    await mkdir(opts.balances, { recursive: true, mode: 0o700 });
    await mkdir(opts.profile, { recursive: true, mode: 0o700 });
    await chmod(opts.profile, 0o700);
    await allowDownloads(opts.profile);
    // A window an earlier batch left open already has its sign-ins and a
    // port: use it as it is. Otherwise sign in first, with no port.
    let port = await runningPort(opts.profile);
    if (!port) {
      const win = await launchSignInChrome({ profile: opts.profile, urls: [launcher.url], executable: opts.chrome });
      if (!(await passwordManagerInstalled(opts.profile))) {
        say("batch", "No password manager in this window yet: install 1Password in it once (Chrome Web Store), sign in to it, then rerun.", true);
      }
      say("batch", "In the Cashcast window: click each bank, sign in, then click Done.", true);
      // Waiting for Done is the whole sign-in time; after it the batch is quick.
      const timeout = new Promise<"late">(r => setTimeout(() => r("late"), opts.waitMs).unref());
      await Promise.race([launcher.done, timeout]);
      port = (await handOver(win, { profile: opts.profile, executable: opts.chrome })).port;
    }
    const hostOf = (u: string) => { try { return new URL(u).hostname; } catch { return ""; } };
    let tabs = (await tabList(port)).filter(t => hostOf(t.url) !== "127.0.0.1");
    // A bank with no tab (the person never clicked it) opens now, in the open window.
    for (const site of sites) {
      if (!tabs.some(t => hostOf(t.url) === hostOf(site.start))) await openTab(port, site.start).catch(() => {});
    }
    tabs = (await tabList(port)).filter(t => hostOf(t.url) !== "127.0.0.1");
    connection = await connectBrowser(port);
    const ctx = connection.context;
    await prepareContext(ctx);
    // Restored tabs load when shown: show each bank tab once, in turn.
    const pages = ownPages(ctx.pages(), await urlsOf(port, tabs.map(t => t.id)));
    for (const page of pages) {
      await page.bringToFront().catch(() => {});
      await page.waitForLoadState("domcontentloaded", { timeout: 15_000 }).catch(() => {});
    }
    // Evidence for one pass, before any script runs: per service, was its link
    // clicked, and does its tab show the signed-in landmark right after the
    // restart. Service ids and yes/no only: no address, title or amount.
    const clicked = launcher.evidence.clicks;
    const picks0 = assignTabs(pages.map(p => p.url()),
      sites.map(s => ({ id: s.id, start: s.start, pattern: SIGNED_IN_URL[s.id] })));
    say("batch", `evidence done=${launcher.evidence.doneAt ? "click" : "late"}`, false);
    await Promise.all(sites.map(async (site, i) => {
      // Evidence must never stop the run.
      try {
      const page = picks0[i] === undefined ? undefined : pages[picks0[i]!];
      const pattern = SIGNED_IN_URL[site.id];
      let signedIn = "no";
      if (page) {
        const byUrl = pattern?.test(page.url()) ?? false;
        const byLandmark = await site.signedIn(page).first().isVisible({ timeout: 3_000 }).catch(() => false);
        signedIn = byUrl || byLandmark ? "yes" : "no";
      }
      say("batch", `evidence ${site.id} clicked=${clicked.has(site.id) ? "yes" : "no"} tab=${page ? "yes" : "no"} signedin=${signedIn}`, false);
      } catch { /* no evidence line for this service */ }
    }));
    const picks = assignTabs(pages.map(p => p.url()),
      sites.map(s => ({ id: s.id, start: s.start, pattern: SIGNED_IN_URL[s.id] })));
    await Promise.all(sites.map(async (site, i) => {
      const page = picks[i] === undefined ? undefined : pages[picks[i]!];
      if (!page) return emit(blocked(site.id));
      const result = await runContext(site, {
        ...opts, service: site.id, headed: true,
        balances: join(opts.balances, `${site.id}-balances.json`),
      }, async () => ctx, page).catch(() => blocked(site.id));
      emit(result);
    }));
  } catch {
    for (const site of sites) emit(blocked(site.id));
  } finally {
    // Disconnect only. The window stays open for the next run to reuse.
    await connection?.browser.close().catch(() => {});
    await launcher?.close().catch(() => {});
  }
}

function blocked(service: string): Result {
  return { service, status: "stopped", step: "start", reason: "blocked", files: [], balances: 0 };
}

export async function runBatch(sites: Site[], opts: BatchOptions, emit: (result: Result) => void) {
  if (opts.profile && !opts.fixtures) return runReal(sites, { ...opts, profile: opts.profile }, emit);
  let browser: Browser;
  try {
    await mkdir(opts.balances, { recursive: true, mode: 0o700 });
    browser = await chromium.launch({
      channel: opts.chrome ? undefined : "chrome",
      executablePath: opts.chrome,
      headless: !!opts.fixtures,
      args: ["--use-mock-keychain", "--password-store=basic"],
      timeout: 60_000,
    });
  } catch {
    for (const site of sites) emit(blocked(site.id));
    return;
  }

  let notified = false;
  const onWait = () => {
    if (notified) return;
    notified = true;
    say("batch", "Finish signing in directly in each Cashcast browser window.", !opts.fixtures);
  };

  try {
    await Promise.all(sites.map(async site => {
      const result = await runContext(site, {
        ...opts, service: site.id, headed: true, onWait,
        balances: join(opts.balances, `${site.id}-balances.json`),
      }, () => browser.newContext({ acceptDownloads: true, serviceWorkers: opts.fixtures ? "block" : "allow" }))
        .catch(() => blocked(site.id));
      emit(result);
    }));
  } finally {
    await browser.close().catch(() => {});
  }
}
