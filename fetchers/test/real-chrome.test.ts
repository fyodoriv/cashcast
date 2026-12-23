// Hypothesis: a hands-off tab watcher keeps Playwright off a sign-in page.
// Measure with node --test fetchers/test/real-chrome.test.ts.
// Success: no CDP connection before a signed-in URL, safe argv, no URL in output.
// Pivot: any early connection, automation flag or printed URL.
import assert from "node:assert/strict";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import { test } from "node:test";
import * as rc from "../src/real-chrome.ts";
import { assignTabs, attachToTab, attachWhenReady, chromeArgv, connectBrowser, waitForAllReady, waitForSignedIn } from "../src/real-chrome.ts";

const CANARY = "canary-host.invalid";

async function fake(url: () => string) {
  const hits = { list: 0, other: 0, upgrades: 0 };
  const server: Server = createServer((req, res) => {
    if (req.url === "/json/list") {
      hits.list++;
      res.setHeader("content-type", "application/json");
      res.end(JSON.stringify([{ type: "page", url: url() }]));
    } else {
      hits.other++;
      res.statusCode = 404;
      res.end();
    }
  });
  server.on("upgrade", (_req, socket) => { hits.upgrades++; socket.destroy(); });
  await new Promise<void>(r => server.listen(0, "127.0.0.1", r));
  return { hits, port: (server.address() as AddressInfo).port, close: () => server.close() };
}

test("argv keeps the profile, the mock keychain and the real window", () => {
  const argv = chromeArgv({ profile: "/p", urls: ["https://a.example/", "https://b.example/"] });
  for (const want of ["--user-data-dir=/p", "--remote-debugging-port=0", "--use-mock-keychain",
    "--password-store=basic", "--no-first-run", "--no-default-browser-check",
    "https://a.example/", "https://b.example/"]) assert.ok(argv.includes(want), want);
  for (const bad of ["--enable-automation", "--disable-extensions", "--headless"]) {
    assert.ok(!argv.some(a => a.startsWith(bad)), bad);
  }
});

test("no CDP connection before a signed-in URL, one after", async t => {
  let url = `https://${CANARY}/login`;
  const srv = await fake(() => url);
  t.after(() => srv.close());
  const pattern = new RegExp(`^https://${CANARY.replaceAll(".", "\\.")}/home`);
  const waiting = waitForSignedIn({ port: srv.port, pattern, timeoutMs: 5000, pollMs: 20 });
  // Wait for the third poll, not a fixed 200 ms: a busy computer polled fewer times (2026-12-22).
  for (let i = 0; i < 250 && srv.hits.list < 3; i++) await new Promise(r => setTimeout(r, 20));
  assert.ok(srv.hits.list >= 3);
  assert.equal(srv.hits.other, 0);
  assert.equal(srv.hits.upgrades, 0);
  url = `https://${CANARY}/home`;
  assert.equal(await waiting, "in");
  assert.equal(srv.hits.other + srv.hits.upgrades, 0);
  // Only now does Playwright connect (the fake has no DevTools: it fails).
  await assert.rejects(attachToTab(srv.port, u => pattern.test(u)));
  assert.ok(srv.hits.other + srv.hits.upgrades >= 1);
});

test("the wait times out without connecting, and returns no URL", async t => {
  const srv = await fake(() => `https://${CANARY}/login`);
  t.after(() => srv.close());
  const seen = await waitForSignedIn({ port: srv.port, pattern: /^never$/, timeoutMs: 100, pollMs: 20 });
  // The only value out is a fixed word; the batch prints fixed status lines only.
  assert.equal(seen, "timeout");
  assert.ok(!JSON.stringify(seen).includes(CANARY));
  assert.equal(srv.hits.other + srv.hits.upgrades, 0);
});

async function fakeTabs(tabs: () => { id: string; url: string }[]) {
  const hits = { list: 0, other: 0, upgrades: 0 };
  const server: Server = createServer((req, res) => {
    if (req.url === "/json/list") {
      hits.list++;
      res.setHeader("content-type", "application/json");
      res.end(JSON.stringify(tabs().map(t => ({ ...t, type: "page" }))));
    } else {
      hits.other++;
      res.statusCode = 404;
      res.end();
    }
  });
  server.on("upgrade", (_req, socket) => { hits.upgrades++; socket.destroy(); });
  await new Promise<void>(r => server.listen(0, "127.0.0.1", r));
  return { hits, port: (server.address() as AddressInfo).port, close: () => server.close() };
}

const FAST = { settleMs: 100, stableMs: 150, pollMs: 20 };
const wait = (ms: number) => new Promise(r => setTimeout(r, ms));

test("no attach while one tab is still on its first settled URL; one attach after all moved and stayed", async t => {
  const tabs = [
    { id: "a", url: `https://${CANARY}/login-a` },
    { id: "b", url: `https://${CANARY}/login-b` },
  ];
  const srv = await fakeTabs(() => tabs);
  t.after(() => srv.close());
  let attaches = 0;
  const run = attachWhenReady({
    port: srv.port, timeoutMs: 10_000, ...FAST,
    attach: async () => { attaches++; return "attached"; },
  });
  await wait(300);
  tabs[0]!.url = `https://${CANARY}/home-a`; // only tab a left its sign-in page
  await wait(500);
  assert.equal(attaches, 0);
  assert.equal(srv.hits.other + srv.hits.upgrades, 0);
  tabs[1]!.url = `https://${CANARY}/home-b`;
  await wait(60);
  assert.equal(attaches, 0, "not ready until the new URL stayed");
  const done = await run;
  assert.equal(done.via, "ready");
  assert.equal(attaches, 1);
  assert.equal(srv.hits.other + srv.hits.upgrades, 0, "the fake attach made no connection");
});

test("an explicit signed-in pattern makes a tab ready at once", async t => {
  const srv = await fakeTabs(() => [{ id: "a", url: `https://${CANARY}/home` }]);
  t.after(() => srv.close());
  const seen = await waitForAllReady({
    port: srv.port, timeoutMs: 5000, ...FAST, patterns: [new RegExp(`^https://${CANARY.replaceAll(".", "\\.")}/home`)],
  });
  assert.equal(seen, "ready");
});

test("at the deadline it attaches exactly once, with a real connection attempt", async t => {
  const srv = await fakeTabs(() => [{ id: "a", url: `https://${CANARY}/login` }]);
  t.after(() => srv.close());
  await assert.rejects(attachWhenReady({
    port: srv.port, timeoutMs: 300, ...FAST, attach: () => connectBrowser(srv.port),
  }));
  // One connectOverCDP reads /json/version once (the fake has no DevTools).
  assert.equal(srv.hits.other, 1);
});

test("setup runs before the first bank URL is opened, and no connection is open while waiting", async t => {
  const events: string[] = [];
  const opened: { id: string; url: string }[] = [];
  const hits = { other: 0, upgrades: 0 };
  const server: Server = createServer((req, res) => {
    res.setHeader("content-type", "application/json");
    if (req.url === "/json/list") res.end(JSON.stringify(opened.map(o => ({ ...o, type: "page" }))));
    else if (req.url?.startsWith("/json/new?") && req.method === "PUT") {
      const tab = { id: `t${opened.length}`, url: decodeURIComponent(req.url.slice("/json/new?".length)) };
      opened.push(tab);
      events.push("open");
      res.end(JSON.stringify(tab));
    } else { hits.other++; res.statusCode = 404; res.end(); }
  });
  server.on("upgrade", (_req, socket) => { hits.upgrades++; socket.destroy(); });
  await new Promise<void>(r => server.listen(0, "127.0.0.1", r));
  t.after(() => server.close());
  const port = (server.address() as AddressInfo).port;
  const ids = await rc.openTabsAfterSetup({
    port, urls: [`https://${CANARY}/a`, `https://${CANARY}/b`],
    // The extension reads disabled: the setup step turns it on.
    setup: async () => { events.push("enable"); },
  });
  assert.deepEqual(events, ["enable", "open", "open"]);
  assert.deepEqual(ids, ["t0", "t1"]);
  await waitForAllReady({ port, timeoutMs: 150, ids, ...FAST });
  assert.equal(hits.other + hits.upgrades, 0, "no connection while waiting");
});

test("a stray tab that never moves does not hold the batch", async t => {
  const tabs = [
    { id: "a", url: `https://${CANARY}/login-a` },
    { id: "stray", url: `https://${CANARY}/never-moves` },
  ];
  const srv = await fakeTabs(() => tabs);
  t.after(() => srv.close());
  const run = waitForAllReady({ port: srv.port, timeoutMs: 3000, ids: ["a"], ...FAST });
  await wait(250);
  tabs[0]!.url = `https://${CANARY}/home-a`;
  assert.equal(await run, "ready");
});

// Review 1220 #10: a sign-in moves through code pages. One URL change and a
// short quiet time is not signed in.
test("a tab that moves login, then a code page, then stays quiet is not ready", async t => {
  const tabs = [{ id: "a", url: `https://${CANARY}/login` }];
  const srv = await fakeTabs(() => tabs);
  t.after(() => srv.close());
  // Scaled: the quiet time is 600 ms here; the real default is far longer.
  const run = waitForAllReady({ port: srv.port, timeoutMs: 700, settleMs: 100, stableMs: 600, pollMs: 20 });
  await wait(150);
  tabs[0]!.url = `https://${CANARY}/code`;
  assert.equal(await run, "timeout", "a short quiet time on a code page must not count");
});

test("the default quiet time for a tab with no explicit pattern is at least 30 s", () => {
  assert.ok((rc as unknown as { DEFAULT_STABLE_MS?: number }).DEFAULT_STABLE_MS! >= 30_000);
});

test("a tab that reached the deadline does not wait the full limit a second time", () => {
  const remaining = (rc as unknown as { remainingWaitMs: (v: string, w: number, s: number) => number }).remainingWaitMs;
  assert.equal(remaining("ready", 600_000, 5_000), 600_000);
  assert.equal(remaining("deadline", 600_000, 5_000), 5_000);
});

test("assignTabs gives each service its own tab", () => {
  const sites = [
    { id: "a", start: "https://a.example/", pattern: /^https:\/\/a\.example\/in/ },
    { id: "b", start: "https://b.example/" },
    { id: "c", start: "https://c.example/" },
  ];
  assert.deepEqual(assignTabs(["https://b.example/x", "https://login.example/", "https://a.example/in"], sites),
    [2, 0, 1]);
});
