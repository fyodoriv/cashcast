// Hypothesis: one plain Chrome process in the kept profile gives one window
// and keeps the person's password manager (owner rule, 2026-12-21).
// Measure with node --test fetchers/test/one-window.test.ts.
// Success: one browser process and one tab per site per batch; a second batch
// reuses it; no --disable-extensions or --enable-automation flag.
// Pivot: any second process, or an automation flag in the argument list.
import assert from "node:assert/strict";
import { chmod, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { runBatch } from "../src/batch.ts";
import { TODAY } from "./helpers.ts";
import { SITES } from "../src/sites/index.ts";

// A stand-in for Chrome: logs its argument list, writes DevToolsActivePort and
// answers the few HTTP calls the batch makes. It has no DevTools socket, so the
// batch's one attach fails and every site reports "blocked": the test reads
// the log, not the results.
const FAKE = `#!/usr/bin/env node
const { appendFileSync, writeFileSync } = require("node:fs");
const http = require("node:http");
const { join } = require("node:path");
const argv = process.argv.slice(2);
const dir = argv.find(a => a.startsWith("--user-data-dir=")).slice(16);
const tabs = [{ id: "blank", type: "page", url: "about:blank" }];
const log = (o) => appendFileSync(process.env.FAKE_LOG, JSON.stringify(o) + "\\n");
log({ kind: "start", argv, pid: process.pid });
const server = http.createServer((req, res) => {
  res.setHeader("content-type", "application/json");
  if (req.url === "/json/list") return res.end(JSON.stringify(tabs));
  if (req.url === "/json/version") return res.end(JSON.stringify({ Browser: "fake" }));
  if (req.url.startsWith("/json/new?")) {
    const tab = { id: "t" + tabs.length, type: "page", url: req.url.slice(10) };
    tabs.push(tab);
    log({ kind: "tab", url: tab.url });
    return res.end(JSON.stringify(tab));
  }
  if (req.url.startsWith("/json/close/")) return res.end("closed");
  res.statusCode = 404; res.end();
});
server.listen(0, "127.0.0.1", () => {
  writeFileSync(join(dir, "DevToolsActivePort"), server.address().port + "\\n/devtools/browser/x\\n");
});
process.on("SIGTERM", () => process.exit(0));
`;

test("an attended batch opens one browser process with a tab per site, and a second batch reuses it", { timeout: 120_000 }, async t => {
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
  t.after(async () => {
    const pid = (await readFile(log, "utf8").catch(() => "")).split("\n").map(l => l && JSON.parse(l)).find(r => r?.pid)?.pid;
    if (pid) process.kill(pid);
    await rm(work, { recursive: true, force: true });
  });
  const batch = () => runBatch([SITES.cibc, SITES.td], opts, () => {});
  await batch();
  const rows = (await readFile(log, "utf8")).trim().split("\n").map(l => JSON.parse(l));
  const starts = rows.filter(r => r.kind === "start");
  assert.equal(starts.length, 1, "one browser process");
  const argv: string[] = starts[0].argv;
  assert.ok(argv.includes(`--user-data-dir=${profile}`), "the kept profile");
  for (const want of ["--use-mock-keychain", "--password-store=basic"]) assert.ok(argv.includes(want), want);
  for (const bad of ["--disable-extensions", "--enable-automation", "--headless"]) {
    assert.ok(!argv.some(a => a.startsWith(bad)), bad);
  }
  assert.deepEqual(rows.filter(r => r.kind === "tab").map(r => r.url),
    [SITES.cibc.start, SITES.td.start], "one tab per site");

  // The window stays open after the batch. A second batch reuses it: no new process.
  await batch();
  const again = (await readFile(log, "utf8")).trim().split("\n").map(l => JSON.parse(l));
  assert.equal(again.filter(r => r.kind === "start").length, 1, "the second batch started no browser");
  assert.equal(again.filter(r => r.kind === "tab").length, 2, "it reused the two tabs already open, adding none");
});
