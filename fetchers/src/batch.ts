// One attended invocation owns the browser. With `profile`, every provider
// is a tab of one window in the person's cashcast Chrome profile, which keeps
// their password manager extension between runs (owner rule, 2026-12-20).
// Without it each provider owns a temporary context, with no shared cookies,
// password references or saved profiles.
import { chmod, copyFile, mkdir, readdir, writeFile } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
import { chromium, type Browser, type BrowserContext } from "playwright-core";
import { assignTabs, attachWhenReady, connectBrowser, launchRealChrome, openTabsAfterSetup, ownPages, remainingWaitMs, SIGNED_IN_URL, urlsOf } from "./real-chrome.ts";
import { allowDownloads, type Options, prepareContext, type Result, runContext, say, type Site } from "./site.ts";

type BatchOptions = Pick<Options, "inbox" | "balances" | "today" | "monthly" | "fixtures" |
  "shapeDir" | "waitMs" | "stepMs" | "chrome"> & { profile?: string };

/** The 1Password extension's Chrome Web Store id. */
const PASSWORDS_ID = "aeblfdkhhhdcdjpifhhbdiojplfjncoa";

/** Playwright switches that stop Chrome from loading or downloading an extension. */
const EXTENSION_BLOCKERS = ["--disable-extensions", "--enable-automation", "--disable-background-networking",
  "--disable-component-update", "--disable-default-apps"];

/** Asks Chrome to install the person's password manager in this profile by
 * itself (its "External Extensions" list), and lets the extension reach the
 * 1Password app: Chrome reads app links ("native messaging hosts") from the
 * profile folder, so the person's own link file is copied in. Only that file. */
async function linkPasswordApp(profile: string) {
  const ext = join(profile, "External Extensions");
  await mkdir(ext, { recursive: true, mode: 0o700 });
  await writeFile(join(ext, `${PASSWORDS_ID}.json`),
    JSON.stringify({ external_update_url: "https://clients2.google.com/service/update2/crx" }), { mode: 0o600 });
  const name = "com.1password.1password.json";
  const from = join(homedir(), "Library/Application Support/Google/Chrome/NativeMessagingHosts", name);
  const dir = join(profile, "NativeMessagingHosts");
  await mkdir(dir, { recursive: true, mode: 0o700 });
  await copyFile(from, join(dir, name)).catch(() => {});
}

/** Chrome keeps an extension it installed by itself turned off until someone
 * turns it on. Waits for the download, then uses Chrome's own extensions page.
 * Never throws: without the extension the person can still type a sign-in. */
async function enablePasswordExtension(ctx: BrowserContext, profile: string): Promise<"on" | "missing"> {
  try {
    const dir = join(profile, "Default", "Extensions", PASSWORDS_ID);
    for (let i = 0; i < 30 && !(await readdir(dir).catch(() => [])).length; i++) {
      await new Promise(r => setTimeout(r, 2000));
    }
    const page = await ctx.newPage();
    try {
      await page.goto("chrome://extensions/");
      const toggle = page.locator(`extensions-item#${PASSWORDS_ID} cr-toggle#enableToggle`);
      await toggle.waitFor({ timeout: 15_000 });
      if ((await toggle.getAttribute("aria-pressed")) !== "true") await toggle.click();
    } finally {
      await page.close().catch(() => {});
    }
    return "on";
  } catch {
    // The sign-in tabs still open.
    return "missing";
  }
}

/** One window, one tab per provider, in the person's cashcast profile. */
async function runShared(sites: Site[], opts: BatchOptions & { profile: string }, emit: (result: Result) => void) {
  let ctx: BrowserContext;
  try {
    await mkdir(opts.balances, { recursive: true, mode: 0o700 });
    await mkdir(opts.profile, { recursive: true, mode: 0o700 });
    await chmod(opts.profile, 0o700);
    await allowDownloads(opts.profile);
    if (!opts.fixtures) await linkPasswordApp(opts.profile);
    ctx = await chromium.launchPersistentContext(opts.profile, {
      channel: opts.chrome ? undefined : "chrome",
      executablePath: opts.chrome,
      headless: !!opts.fixtures,
      acceptDownloads: true,
      viewport: null,
      args: ["--use-mock-keychain", "--password-store=basic"],
      // The person's password manager extension must load in this window.
      ignoreDefaultArgs: opts.fixtures ? undefined : EXTENSION_BLOCKERS,
      timeout: 60_000,
    });
    await prepareContext(ctx, opts.fixtures);
  } catch {
    for (const site of sites) emit(blocked(site.id));
    return;
  }
  if (!opts.fixtures) await enablePasswordExtension(ctx, opts.profile);
  let notified = false;
  const onWait = () => {
    if (notified) return;
    notified = true;
    say("batch", "Finish signing in on each tab of the Cashcast browser window.", !opts.fixtures);
  };
  try {
    await Promise.all(sites.map(async site => {
      const result = await runContext(site, {
        ...opts, service: site.id, headed: true, onWait,
        balances: join(opts.balances, `${site.id}-balances.json`),
      }, async () => ctx, ctx).catch(() => blocked(site.id));
      emit(result);
    }));
  } finally {
    await ctx.close().catch(() => {});
  }
}

/** Headed run in the person's own Chrome, started as a plain process. While
 * any tab may still be signing in nothing attaches: only tab URLs are read.
 * One connection per batch, once every tab is ready or the wait is over.
 * Chrome starts on an empty page. One short connection turns the password
 * extension on, then closes; only then are the bank tabs opened over HTTP. */
async function runReal(sites: Site[], opts: BatchOptions & { profile: string }, emit: (result: Result) => void) {
  let chrome: Awaited<ReturnType<typeof launchRealChrome>>;
  try {
    await mkdir(opts.balances, { recursive: true, mode: 0o700 });
    await mkdir(opts.profile, { recursive: true, mode: 0o700 });
    await chmod(opts.profile, 0o700);
    await allowDownloads(opts.profile);
    await linkPasswordApp(opts.profile);
    chrome = await launchRealChrome({ profile: opts.profile, urls: [], executable: opts.chrome });
  } catch {
    for (const site of sites) emit(blocked(site.id));
    return;
  }
  let connection: Awaited<ReturnType<typeof connectBrowser>> | undefined;
  try {
    const ids = await openTabsAfterSetup({
      port: chrome.port, urls: sites.map(s => s.start),
      setup: async () => {
        let c: Awaited<ReturnType<typeof connectBrowser>> | undefined;
        try {
          c = await connectBrowser(chrome.port);
          if ((await enablePasswordExtension(c.context, opts.profile)) !== "on") say("batch", "password extension not ready", false);
        } catch {
          say("batch", "password extension not ready", false);
        } finally {
          await c?.browser.close().catch(() => {});
        }
      },
    });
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
      }, async () => ctx, ctx, page).catch(() => blocked(site.id));
      emit(result);
    }));
  } catch {
    for (const site of sites) emit(blocked(site.id));
  } finally {
    await connection?.browser.close().catch(() => {});
    await chrome.close().catch(() => {});
  }
}

function blocked(service: string): Result {
  return { service, status: "stopped", step: "start", reason: "blocked", files: [], balances: 0 };
}

export async function runBatch(sites: Site[], opts: BatchOptions, emit: (result: Result) => void) {
  if (opts.profile && !opts.fixtures) return runReal(sites, { ...opts, profile: opts.profile }, emit);
  if (opts.profile) return runShared(sites, { ...opts, profile: opts.profile }, emit);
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
