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
// canary leak means the route is dropped for the next best (decision 0021).
// Anchor: Chrome DevTools "auto connect" (Chrome 144+); playwright-core 1.65.1
// channelSessions (DevToolsActivePort).
import assert from "node:assert/strict";
import { execFile, spawn, type ChildProcess } from "node:child_process";
import { mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { createServer, type Server } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { CANARIES, TODAY, serve } from "./helpers.ts";
import { td } from "./site-fixtures.ts";
import { ownerEndpoint } from "../src/owner-chrome.ts";

const cli = fileURLToPath(new URL("../src/cli.ts", import.meta.url));
const CHROME = process.env.CASHCAST_FETCH_CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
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

test("attached to a running Chrome, a bank downloads in its own tab and foreign tabs stay untouched", async t => {
  const hits: Record<string, number> = {};
  const server: Server = createServer((req, res) => {
    hits[req.url ?? ""] = (hits[req.url ?? ""] ?? 0) + 1;
    res.setHeader("content-type", "text/html");
    res.end(`<!doctype html><title>${req.url?.slice(1)}</title><body>${req.url?.slice(1)}</body>`);
  });
  await new Promise<void>(r => server.listen(0, "127.0.0.1", r));
  const base = `http://127.0.0.1:${(server.address() as { port: number }).port}`;
  const profile = await mkdtemp(join(tmpdir(), "cashcast-owner-chrome-"));
  const work = await mkdtemp(join(tmpdir(), "cashcast-owner-run-"));
  const fixtures = await serve(td(true));
  let chrome: ChildProcess | undefined;
  t.after(async () => {
    chrome?.kill();
    server.close();
    for (const p of [profile, work, fixtures]) await rm(p, { recursive: true, force: true });
  });
  // The stand-in for the owner's Chrome: it listens like the chrome://inspect switch does.
  chrome = spawn(CHROME, [
    `--user-data-dir=${profile}`, "--remote-debugging-port=0", "--headless=new", "--no-first-run",
    "--no-default-browser-check", "--use-mock-keychain", "--password-store=basic",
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
  const { stdout, stderr } = await promisify(execFile)(process.execPath, [
    cli, "batch", "td", "--headed", "--owner-chrome", "--fixtures", fixtures, "--today", TODAY,
    "--inbox", inbox, "--balances", balances, "--shape-dir", join(work, "shapes"), "--wait-seconds", "5",
  ], { timeout: 180_000, env: { ...process.env, CASHCAST_OWNER_CHROME_DIR: profile } });

  const results = stdout.trim().split("\n").map(l => JSON.parse(l));
  assert.deepEqual(results.map(r => [r.service, r.status]), [["td", "ok"]], stdout + stderr);
  assert.equal((await readdir(inbox)).length, 1);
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
  for (const c of FOREIGN) assert.equal(hits[`/${c}`], 1);
});
