// Hypothesis: sign-in in a Chrome with no debugging port, then a hand-over of the
// same kept profile, gives one window at a time and keeps the password manager.
// Measure with node --test fetchers/test/one-window.test.ts.
// Success: first start has no port and opens the start page; the second start has
// a port and restores the tabs, after the first exited; a second batch reuses it;
// no --disable-extensions or --enable-automation flag.
// Pivot: any overlap of two processes, a port during sign-in, or an automation flag.
import assert from "node:assert/strict";
import { chmod, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { runBatch } from "../src/batch.ts";
import { TODAY } from "./helpers.ts";
import { SITES } from "../src/sites/index.ts";

// A stand-in for Chrome: logs its argument list and its exit. It writes
// DevToolsActivePort only when started with a debugging port, and answers the
// few HTTP calls the batch makes. It has no DevTools socket, so the batch's one
// attach fails and every site reports "blocked": the test reads the log.
const FAKE = `#!/usr/bin/env node
const { appendFileSync, writeFileSync } = require("node:fs");
const http = require("node:http");
const { join } = require("node:path");
const argv = process.argv.slice(2);
const dir = argv.find(a => a.startsWith("--user-data-dir=")).slice(16);
const tabs = argv.filter(a => /^https?:/.test(a)).map((url, i) => ({ id: "t" + i, type: "page", url }));
const log = (o) => appendFileSync(process.env.FAKE_LOG, JSON.stringify(o) + "\\n");
log({ kind: "start", argv, pid: process.pid, at: Date.now() });
if (argv.some(a => a.startsWith("--remote-debugging-port"))) {
  const server = http.createServer((req, res) => {
    res.setHeader("content-type", "application/json");
    if (req.url === "/json/list") return res.end(JSON.stringify(tabs));
    if (req.url === "/json/version") return res.end(JSON.stringify({ Browser: "fake" }));
    if (req.url.startsWith("/json/new?")) {
      const tab = { id: "n" + tabs.length, type: "page", url: req.url.slice(10) };
      tabs.push(tab);
      log({ kind: "tab", url: tab.url });
      return res.end(JSON.stringify(tab));
    }
    res.statusCode = 404; res.end();
  });
  server.listen(0, "127.0.0.1", () => {
    writeFileSync(join(dir, "DevToolsActivePort"), server.address().port + "\\n/devtools/browser/x\\n");
  });
}
process.on("SIGTERM", () => { log({ kind: "exit", pid: process.pid, at: Date.now() }); process.exit(0); });
setInterval(() => {}, 1000);
`;

test("an attended batch signs in with no port, hands over once, and a second batch reuses the window", { timeout: 120_000 }, async t => {
  const work = await mkdtemp(join(tmpdir(), "cashcast-onewindow-"));
  const chrome = join(work, "fake-chrome");
  await writeFile(chrome, FAKE);
  await chmod(chrome, 0o755);
  const profile = join(work, "profile");
  await mkdir(profile, { recursive: true });
  const log = join(work, "log.jsonl");
  process.env.FAKE_LOG = log;
  const opts = {
    inbox: join(work, "inbox"), balances: join(work, "balances"), today: TODAY, monthly: false,
    waitMs: 800, stepMs: 500, chrome, profile,
  };
  const read = async () => (await readFile(log, "utf8")).trim().split("\n").map(l => JSON.parse(l));
  t.after(async () => {
    for (const r of (await read().catch(() => [])).filter(r => r.kind === "start")) {
      try { process.kill(r.pid); } catch { /* already gone */ }
    }
    await rm(work, { recursive: true, force: true });
  });
  const batch = () => runBatch([SITES.cibc, SITES.td], opts, () => {});
  await batch();
  const rows = await read();
  const starts = rows.filter(r => r.kind === "start");
  assert.equal(starts.length, 2, "one sign-in window, then one hand-over window");
  const [signIn, over]: { argv: string[]; at: number }[] = starts;
  assert.ok(!signIn.argv.some(a => a.startsWith("--remote-debugging")), "no debugging port during sign-in");
  assert.ok(signIn.argv.some(a => /^http:\/\/127\.0\.0\.1:\d+\/$/.test(a)), "the window opens on the local start page");
  assert.ok(over.argv.includes("--remote-debugging-port=0"), "the hand-over has a port");
  assert.ok(over.argv.includes("--restore-last-session"), "and restores the tabs");
  const exit = rows.find(r => r.kind === "exit")!;
  assert.ok(exit && exit.at <= over.at, "the sign-in window quit before the hand-over started");
  for (const a of [signIn.argv, over.argv]) {
    assert.ok(a.includes(`--user-data-dir=${profile}`), "the kept profile");
    for (const want of ["--use-mock-keychain", "--password-store=basic"]) assert.ok(a.includes(want), want);
    for (const bad of ["--disable-extensions", "--enable-automation", "--headless"]) {
      assert.ok(!a.some(x => x.startsWith(bad)), bad);
    }
  }
  assert.deepEqual(rows.filter(r => r.kind === "tab").map(r => r.url).sort(),
    [SITES.cibc.start, SITES.td.start].sort(), "a bank the person never clicked opens after the hand-over");

  // The window stays open after the batch. A second batch reuses it: no new process.
  await batch();
  assert.equal((await read()).filter(r => r.kind === "start").length, 2, "the second batch started no browser");
});
