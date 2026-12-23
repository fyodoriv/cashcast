// Hypothesis: banks that reject the cashcast window accept the owner's own
// trusted Chrome, so scripts attached to it get a download where the cashcast
// window got an error page, and they do it without touching any other tab.
// Measurement: `cd fetchers && node --test test/owner-chrome.test.ts` (a
// stand-in Chrome started with a remote debugging port and its own data dir
// writes the same DevToolsActivePort file as the chrome://inspect switch);
// live: `bin/cashcast fetch run --headed` with `fetch.browser = owner`, banks
// downloaded out of 4.
// Success: the fixture bank downloads through the attached browser, 2 foreign
// tabs keep their URL and load once, 0 canaries reach any output or file, the
// stand-in Chrome is still running. Pivot: any foreign-tab read, reload or
// canary leak means the route is dropped for the next best (decision 0022).
// Anchor: Chrome DevTools "auto connect" (Chrome 144+); playwright-core 1.65.1
// channelSessions (DevToolsActivePort).
import assert from "node:assert/strict";
import { execFile, spawn, type ChildProcess } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { createServer, type Server } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { chromium } from "playwright-core";
import { CANARIES, TODAY, serve } from "./helpers.ts";
import { td } from "./site-fixtures.ts";
import { attachWithRetry, ownerEndpoint, ownTabs } from "../src/owner-chrome.ts";

const cli = fileURLToPath(new URL("../src/cli.ts", import.meta.url));
// The stand-in is a real Chrome: a named one when set, else the Mac app, else the
// one on PATH (CI installs google-chrome), else the Playwright browser.
const CHROME = process.env.CASHCAST_FETCH_CHROME || [
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/usr/bin/google-chrome", "/opt/google/chrome/chrome",
].find(p => existsSync(p)) || chromium.executablePath();
const FOREIGN = ["CANARY-FOREIGN-ONE", "CANARY-FOREIGN-TWO"];

async function until<T>(fn: () => Promise<T | undefined>, ms = 120_000): Promise<T> {
  const end = Date.now() + ms;
  for (;;) {
    const v = await fn().catch(() => undefined);
    if (v !== undefined) return v;
    if (Date.now() > end) throw new Error("timeout");
    await new Promise(r => setTimeout(r, 200));
  }
}

test("DevToolsActivePort is read as a loopback endpoint or refused", async t => {
  const dir = await mkdtemp(join(tmpdir(), "cashcast-owner-dir-"));
  t.after(() => rm(dir, { recursive: true, force: true }));
  assert.equal(await ownerEndpoint(dir), undefined);
  await writeFile(join(dir, "DevToolsActivePort"), "9333\n/devtools/browser/abc-123\n");
  assert.equal(await ownerEndpoint(dir), "ws://127.0.0.1:9333/devtools/browser/abc-123");
  for (const bad of ["x\n/devtools/browser/a", "9333\n//evil.example/devtools/browser/a", "9333\n/other", "99999\n/devtools/browser/a", ""]) {
    await writeFile(join(dir, "DevToolsActivePort"), bad);
    assert.equal(await ownerEndpoint(dir), undefined);
  }
});

test("owner mode with no remote debugging blocks every bank and prints no path", async t => {
  const dir = await mkdtemp(join(tmpdir(), "cashcast-owner-dir-"));
  const work = await mkdtemp(join(tmpdir(), "cashcast-owner-run-"));
  t.after(async () => { for (const p of [dir, work]) await rm(p, { recursive: true, force: true }); });
  const { stdout, stderr } = await promisify(execFile)(process.execPath, [
    cli, "batch", "td,cibc", "--headed", "--owner-chrome", "--fixtures", "unused", "--today", TODAY,
    "--inbox", join(work, "inbox"), "--balances", join(work, "bal"),
  ], { env: { ...process.env, CASHCAST_OWNER_CHROME_DIR: dir } });
  const rows = stdout.trim().split("\n").map(l => JSON.parse(l));
  assert.deepEqual(rows.map(r => [r.service, r.status, r.reason]).sort(), [["cibc", "stopped", "blocked"], ["td", "stopped", "blocked"]]);
  assert.match(stderr, /chrome:\/\/inspect\/#remote-debugging/);
  assert.ok(!stderr.includes(dir));
});

/** One stand-in Chrome with two foreign tabs; `delayed` shows the bank's signed-in page only after 4 s. */
async function attachedRun(t: import("node:test").TestContext, delayed: boolean, interrupt?: "SIGINT" | "SIGTERM", popup = false, ownerSaves = false) {
  const hits: Record<string, number> = {};
  let ownerSaving = true;
  let ownFiles = 0;
  const server: Server = createServer((req, res) => {
    hits[req.url ?? ""] = (hits[req.url ?? ""] ?? 0) + 1;
    if (req.url!.startsWith("/own-file")) {
      if (!ownerSaving) return void res.writeHead(204).end(); // no content: Chrome saves nothing
      ownFiles++;
      res.writeHead(200, { "content-type": "text/csv", "content-disposition": `attachment; filename="${req.url!.slice(1)}.csv"` });
      // A slow file: Chrome keeps it as "Unconfirmed N.crdownload" until it ends.
      res.write("a,b\n");
      return void setTimeout(() => res.end(), 600);
    }
    res.setHeader("content-type", "text/html");
    // The owner's own tab saves a file of theirs again and again.
    if (ownerSaves && req.url === `/${FOREIGN[0]}`) {
      return void res.end(`<!doctype html><title>${FOREIGN[0]}</title><script>let n = 0; setInterval(() => { const a = document.createElement("a"); a.href = "/own-file" + n++; a.click(); }, 700);</script>`);
    }
    res.end(`<!doctype html><title>${req.url?.slice(1)}</title><body>${req.url?.slice(1)}</body>`);
  });
  await new Promise<void>(r => server.listen(0, "127.0.0.1", r));
  const base = `http://127.0.0.1:${(server.address() as { port: number }).port}`;
  const profile = await mkdtemp(join(tmpdir(), "cashcast-owner-chrome-"));
  const work = await mkdtemp(join(tmpdir(), "cashcast-owner-run-"));
  const bank = td(true);
  if (delayed) {
    // Signed out at first: the page the bank shows after sign-in appears by itself later.
    for (const k of Object.keys(bank)) {
      bank[k] = (bank[k] as string).replace("<h1>My Accounts</h1>", "<h1 id=\"late\" hidden>My Accounts</h1><script>setTimeout(() => late.hidden = false, 4000)</script>");
    }
  }
  if (interrupt) {
    // Never signed in: the run waits until the signal.
    for (const k of Object.keys(bank)) bank[k] = (bank[k] as string).replace("<h1>My Accounts</h1>", "").replaceAll("tduf-balance-summary", "div");
  }
  if (popup) {
    for (const k of Object.keys(bank)) bank[k] = (bank[k] as string).replace("<h1>", "<script>if (!sessionStorage.opened) { sessionStorage.opened = 1; window.open('about:blank') }</script><h1>");
  }
  // The owner's Chrome opens the signed-in address first; the start page would ask again.
  bank["easyweb.td.com/ui/ew/fs.html"] = bank["easyweb.td.com/index.html"]!;
  for (const k of Object.keys(bank)) bank[k] = (bank[k] as string).replaceAll('href="/index.html"', 'href="/ui/ew/fs.html"');
  bank["easyweb.td.com/index.html"] = "<!doctype html><p>sign in here</p>";
  const fixtures = await serve(bank);
  const ownDownloads = await mkdtemp(join(tmpdir(), "cashcast-owner-dl-"));
  await mkdir(join(profile, "Default"), { recursive: true });
  await writeFile(join(profile, "Default", "Preferences"), JSON.stringify({
    download: { default_directory: ownDownloads, prompt_for_download: false },
    profile: { default_content_setting_values: { automatic_downloads: 1 } },
  }));
  let chrome: ChildProcess | undefined;
  t.after(async () => {
    if (chrome && chrome.exitCode === null) {
      const gone = new Promise(r => chrome!.once("exit", r));
      chrome.kill();
      await gone; // Chrome writes to its profile until it exits
    }
    server.close();
    for (const p of [profile, work, fixtures, ownDownloads]) await rm(p, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  });
  // The stand-in for the owner's Chrome: it listens like the chrome://inspect switch does.
  chrome = spawn(CHROME, [
    `--user-data-dir=${profile}`, "--remote-debugging-port=0", "--headless=new", "--no-first-run",
    "--no-default-browser-check", "--use-mock-keychain", "--password-store=basic",
    "--disable-background-timer-throttling", "--disable-renderer-backgrounding",
    `${base}/${FOREIGN[0]}`, // headless Chrome takes one start URL
  ], { stdio: "ignore" });
  const port = await until(async () => {
    const f = await readFile(join(profile, "DevToolsActivePort"), "utf8");
    return Number.parseInt(f.split("\n")[0], 10) || undefined;
  });
  const list = async () => (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json() as { url: string; type: string }[])
    .filter(p => p.type === "page").map(p => p.url).sort();
  await until(async () => ((await list()).length >= 1 ? true : undefined));
  await fetch(`http://127.0.0.1:${port}/json/new?${base}/${FOREIGN[1]}`, { method: "PUT" });
  await until(async () => ((await list()).length >= 2 ? true : undefined));
  const before = await list();
  assert.equal(before.filter(u => FOREIGN.some(c => u.endsWith(c))).length, 2);

  const inbox = join(work, "inbox");
  const balances = join(work, "balances");
  const started = Date.now();
  if (interrupt) {
    const run = spawn(process.execPath, [
      cli, "batch", "td", "--headed", "--owner-chrome", "--fixtures", fixtures, "--today", TODAY,
      "--inbox", inbox, "--balances", balances, "--wait-seconds", "90",
    ], { stdio: ["ignore", "ignore", "pipe"], env: { ...process.env, CASHCAST_OWNER_CHROME_DIR: profile } });
    t.after(() => void run.kill("SIGKILL"));
    // The first step line: the run has its tab and its signal handlers. No timed wait.
    const started = new Promise<void>(r => run.stderr!.on("data", (d) => { if (String(d).includes("td: starting")) r(); }));
    const exited = new Promise<void>(r => run.once("exit", () => r()));
    await Promise.race([started, exited]);
    assert.equal(run.exitCode, null, "the run is still going when the signal is sent");
    run.kill(interrupt);
    // A second Ctrl-C must not cut the clean-up short.
    setTimeout(() => run.kill(interrupt), 20);
    await exited;
    assert.deepEqual(await list(), before, "the run's own tab is closed; the others stay");
    return { results: [], ms: 0 };
  }
  const { stdout, stderr } = await promisify(execFile)(process.execPath, [
    cli, "batch", "td", "--headed", "--owner-chrome", "--fixtures", fixtures, "--today", TODAY,
    "--inbox", inbox, "--balances", balances, "--shape-dir", join(work, "shapes"), "--wait-seconds", delayed ? "60" : "5",
  ], { timeout: 180_000, env: { ...process.env, CASHCAST_OWNER_CHROME_DIR: profile } });

  const results = stdout.trim().split("\n").map(l => JSON.parse(l));
  assert.deepEqual(results.map(r => [r.service, r.status]), [["td", "ok"]], stdout + stderr);
  // td now saves the all-accounts file and one file per account (main, #114): count what the run reports.
  assert.ok(results[0].files.length >= 1);
  if (ownerSaves) {
    // Every file the owner's tab asked for is in the owner's folder, and nothing else is.
    // The tab goes on saving, so stop it first: a half-saved file has no name of its own yet.
    ownerSaving = false;
    // Name the files that never arrived: a count alone would hide files lost while attached.
    const missing = async () => {
      const names = new Set(await readdir(ownDownloads));
      return Array.from({ length: ownFiles }, (_, i) => `own-file${i}.csv`).filter((n) => !names.has(n));
    };
    await until(async () => ((await missing()).length ? undefined : true), 10_000).catch(() => {});
    assert.ok(ownFiles > 4, `the owner's tab asked for only ${ownFiles} files`);
    assert.deepEqual(await missing(), [], "files the owner asked for never reached their folder");
    const saved = await readdir(ownDownloads);
    assert.deepEqual(saved.filter((n) => !n.startsWith("own-file") && !n.startsWith(".")), [], "no bank file in the owner's folder");
  }
  assert.equal((await readdir(inbox)).length, results[0].files.length);
  // The foreign canaries and the endpoint reach no output and no saved file. The
  // inbox export holds its own synthetic rows by design, so only the bank-page
  // canaries are checked on output and balances.
  const files: string[] = [];
  for (const dir of [inbox, balances]) for (const f of await readdir(dir)) files.push(await readFile(join(dir, f), "utf8"));
  for (const text of [stdout, stderr, ...files]) {
    for (const c of FOREIGN) assert.ok(!text.includes(c));
    assert.ok(!/devtools\/browser|127\.0\.0\.1/.test(text));
  }
  for (const text of [stdout, stderr]) for (const c of CANARIES) assert.ok(!text.includes(c));
  // Chrome still runs; the foreign tabs are the only tabs left, each loaded once.
  assert.deepEqual(await list(), before);
  for (const c of FOREIGN) assert.equal(hits[`/${c}`], 1, JSON.stringify(hits));
  return { results, ms: Date.now() - started };
}

test("attached to a running Chrome, a bank downloads in its own tab and foreign tabs stay untouched", async t => {
  await attachedRun(t, false);
});

test("attaching leaves the owner's own downloads where they go", async t => {
  await attachedRun(t, true, undefined, false, true);
});

test("owner mode notices a finished sign-in on its own tab and goes on with no message from the person", async t => {
  const { results, ms } = await attachedRun(t, true);
  assert.equal(results[0].status, "ok");
  assert.ok(ms >= 3500, "the run waited for the page that shows a finished sign-in");
});

for (const signal of ["SIGINT", "SIGTERM"] as const) {
  test(`owner mode closes its own tabs on ${signal}`, async t => {
    await attachedRun(t, false, signal);
  });
}

test("owner mode closes a popup that its own tab opened", async t => {
  await attachedRun(t, false, undefined, true);
});

test("a signal while a tab is still opening closes that tab before the run ends", async () => {
  const done: string[] = [];
  let opened!: () => void;
  const tabs = ownTabs(() => new Promise(resolve => {
    opened = () => resolve({ close: async () => { await new Promise(r => setTimeout(r, 20)); done.push("closed"); } } as never);
  }));
  const tab = tabs.open().then(() => done.push("handed out"), () => done.push("refused"));
  const stopped = tabs.stop().then(() => done.push("stopped"));
  await new Promise(r => setImmediate(r));
  assert.equal(done.length, 0, "the stop waits for the tab in flight");
  opened();
  await Promise.all([tab, stopped]);
  assert.deepEqual(done.filter(d => d !== "refused"), ["closed", "stopped"]);
  assert.ok(done.includes("refused"));
});

test("the attach waits: refused twice, then accepted, one prompt line; gives up after the time", async () => {
  let calls = 0;
  const said: string[] = [];
  const got = await attachWithRetry(async () => { if (++calls < 3) throw new Error("refused"); return "ok"; },
    { totalMs: 5000, gapMs: 10, onPrompt: () => said.push("prompt") });
  assert.equal(got, "ok");
  assert.equal(calls, 3);
  assert.deepEqual(said, ["prompt"]);
  const never = await attachWithRetry(async () => { throw new Error("refused"); },
    { totalMs: 60, gapMs: 20, onPrompt: () => said.push("again") });
  assert.equal(never, undefined);
  assert.deepEqual(said, ["prompt", "again"]);
});

test("owner-chrome: one request stays open while the owner has not answered", async () => {
  // Chrome's prompt belongs to one request. Dropping it makes a late click do nothing.
  let calls = 0;
  const left: number[] = [];
  const said: string[] = [];
  const got = await attachWithRetry((ms) => {
    calls++; left.push(ms);
    return new Promise<string>((r) => setTimeout(() => r("ok"), 120));
  }, { totalMs: 60_000, gapMs: 10, tellMs: 20, onPrompt: () => said.push("prompt") });
  assert.equal(got, "ok");
  assert.equal(calls, 1);
  assert.ok(left[0]! > 59_000, "the attempt gets all the time that is left");
  assert.deepEqual(said, ["prompt"], "the line is printed while the request waits");
});
