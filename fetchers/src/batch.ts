// One attended invocation owns the browser. Each provider owns a temporary
// context, with no shared cookies, password references or saved profiles.
import { mkdir } from "node:fs/promises";
import { join } from "node:path";
import { chromium, type Browser } from "playwright-core";
import { assignTabs, attachWhenReady, connectBrowser, launchRealChrome, openTabsAfterSetup, ownPages, passwordManagerInstalled, remainingWaitMs, SIGNED_IN_URL, urlsOf } from "./real-chrome.ts";
import { allowDownloads, type Options, prepareContext, type Result, runContext, say, type Site } from "./site.ts";
import { chmod } from "node:fs/promises";

type BatchOptions = Pick<Options, "inbox" | "balances" | "today" | "monthly" | "fixtures" |
  "shapeDir" | "stageDir" | "waitMs" | "stepMs" | "chrome"> & { profile?: string };

/** One window, one tab per provider, in the kept profile (it holds the
 * person's password manager). Chrome starts as a plain process; while anyone
 * may still be signing in nothing attaches (only tab URLs are read), then one
 * connection runs every provider. A Chrome already running in the profile is
 * reused, so a second batch never opens a second window. The window is left
 * open when the batch ends (sessions and the password manager stay usable). */
async function runReal(sites: Site[], opts: BatchOptions & { profile: string }, emit: (result: Result) => void) {
  let chrome: Awaited<ReturnType<typeof launchRealChrome>>;
  try {
    await mkdir(opts.balances, { recursive: true, mode: 0o700 });
    await mkdir(opts.profile, { recursive: true, mode: 0o700 });
    await chmod(opts.profile, 0o700);
    await allowDownloads(opts.profile);
    chrome = await launchRealChrome({ profile: opts.profile, urls: [], executable: opts.chrome, detach: true });
  } catch {
    for (const site of sites) emit(blocked(site.id));
    return;
  }
  if (!opts.fixtures && !(await passwordManagerInstalled(opts.profile))) {
    say("batch", "No password manager in this window yet: install 1Password in it once (Chrome Web Store), sign in to it, then rerun.", true);
  }
  let connection: Awaited<ReturnType<typeof connectBrowser>> | undefined;
  try {
    const ids = await openTabsAfterSetup({ port: chrome.port, urls: sites.map(s => s.start), setup: async () => {} });
    say("batch", "Finish signing in on each tab of the Cashcast browser window.", true);
    const patterns = sites.flatMap(s => SIGNED_IN_URL[s.id] ?? []);
    const attached = await attachWhenReady({
      port: chrome.port, patterns, ids, timeoutMs: opts.waitMs, attach: () => connectBrowser(chrome.port),
    });
    connection = attached.value;
    const waitMs = remainingWaitMs(attached.via, opts.waitMs, opts.stepMs);
    const ctx = connection.context;
    await prepareContext(ctx);
    const pages = ownPages(ctx.pages(), await urlsOf(chrome.port, ids));
    const picks = assignTabs(pages.map(p => p.url()),
      sites.map(s => ({ id: s.id, start: s.start, pattern: SIGNED_IN_URL[s.id] })));
    await Promise.all(sites.map(async (site, i) => {
      const page = picks[i] === undefined ? undefined : pages[picks[i]!];
      if (!page) return emit(blocked(site.id));
      const result = await runContext(site, {
        ...opts, waitMs, service: site.id, headed: true,
        balances: join(opts.balances, `${site.id}-balances.json`),
      }, async () => ctx, page).catch(() => blocked(site.id));
      emit(result);
    }));
  } catch {
    for (const site of sites) emit(blocked(site.id));
  } finally {
    // Disconnect only. The window stays open for the next run to reuse.
    await connection?.browser.close().catch(() => {});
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
