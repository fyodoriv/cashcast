// The money block must hold at the server: a blocked address gets zero requests.
// Playwright's `route` sees only the first address of a redirect chain, so each
// hop is stopped with a CDP pause (src/money-guard.ts). Local server only.
import assert from "node:assert/strict";
import { mkdtemp, rm } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { chromium, type Page } from "playwright-core";
import { runContext, type Site } from "../src/site.ts";
import { cibc } from "../src/sites/cibc.ts";
import { paypal } from "../src/sites/paypal.ts";
import { scotiabank } from "../src/sites/scotiabank.ts";
import { td } from "../src/sites/td.ts";
import { ls, run, TODAY } from "./helpers.ts";
import * as fx from "./site-fixtures.ts";

const PAGES: Record<string, string> = {
  "/": `<h1>Home</h1>`,
  "/money": `<h1>money</h1>`,
  "/sw.js": `self.addEventListener("install", () => self.skipWaiting());
    self.addEventListener("activate", (e) => e.waitUntil(clients.claim()));
    self.addEventListener("fetch", (e) => { if (e.request.url.endsWith("/sw-safe")) e.respondWith(fetch("/money")); });`,
};

test("no request reaches a blocked address through redirects, popups, frames or a service worker", async (t) => {
  let hits = 0;
  let safe = 0;
  const server = createServer((req, res) => {
    const path = req.url!.split("?")[0];
    if (path === "/money") hits++;
    if (path === "/fine") safe++;
    const to = path === "/hop1" ? "/money" : path === "/hop2" ? "/hop1" : path === "/to-fine" ? "/fine" : undefined;
    if (to) return void res.writeHead(302, { location: to }).end();
    res.setHeader("content-type", path === "/sw.js" ? "text/javascript" : "text/html");
    const q = new URL(req.url!, "http://x").searchParams;
    const inner: Record<string, string> = {
      "/link": `<a id="a" href="${q.get("to")}" target="${q.get("target") ?? ""}">go</a>`,
      "/detached": `<button id="a" onclick="const a = document.createElement('a'); a.href = '${q.get("to")}'; a.target = '_blank'; a.click()">go</button>`,
      "/form": `<form action="${q.get("to")}" target="_blank"></form><button id="a" onclick="document.forms[0].submit()">go</button>`,
      "/frame": `<iframe src="${q.get("to")}"></iframe>`,
    };
    res.end(PAGES[path] ?? `<h1>${path.slice(1)}</h1>${inner[path] ?? ""}`);
  });
  await new Promise<void>((r) => server.listen(0, "127.0.0.1", r));
  t.after(() => server.close());
  const port = (server.address() as { port: number }).port;
  const base = `http://127.0.0.1:${port}`;
  const other = `http://localhost:${port}`; // another site: the frame runs in its own process
  const work = await mkdtemp(join(tmpdir(), "cashcast-guard-"));
  t.after(() => rm(work, { recursive: true, force: true }));

  const pause = (p: Page) => p.waitForTimeout(700);
  const go = async (p: Page, kind: string, to: string, target = "") => {
    await p.goto(`${base}/${kind}?to=${encodeURIComponent(to)}&target=${target}`);
    if (kind !== "frame") await p.click("#a");
    await pause(p);
  };
  const link = (p: Page, to: string, target?: string) => go(p, "link", to, target);
  const frame = (p: Page, to: string) => go(p, "frame", to);
  const cases: Record<string, (p: Page) => Promise<void>> = {
    "top, one hop": (p) => link(p, `${base}/hop1`),
    "top, two hops": (p) => link(p, `${base}/hop2`),
    "frame, one hop": (p) => frame(p, `${base}/hop1`),
    "frame, two hops": (p) => frame(p, `${base}/hop2`),
    "other-site frame, one hop": (p) => frame(p, `${other}/hop1`),
    "other-site frame, two hops": (p) => frame(p, `${other}/hop2`),
    "popup link, one hop": (p) => link(p, `${base}/hop1`, "_blank"),
    "popup link, two hops": (p) => link(p, `${base}/hop2`, "_blank"),
    "popup link, straight": (p) => link(p, `${base}/money`, "_blank"),
    "detached link": (p) => go(p, "detached", `${base}/hop1`),
    "form.submit to a new window": (p) => go(p, "form", `${base}/hop1`),
    "window.open": async (p) => {
      await p.goto(base);
      await p.evaluate((u) => { window.open(u); }, `${base}/hop1`).catch(() => {});
      await pause(p);
    },
    "service worker": async (p) => {
      await p.goto(base);
      await p.evaluate(async () => {
        await navigator.serviceWorker.register("/sw.js");
        await navigator.serviceWorker.ready;
      });
      await p.goto(`${base}/sw-safe`).catch(() => {});
      await pause(p);
    },
    "allowed redirect still loads": async (p) => {
      await link(p, `${base}/to-fine`);
      assert.equal(new URL(p.url()).pathname, "/fine");
    },
  };

  const reached: string[] = [];
  for (const [name, act] of Object.entries(cases)) {
    hits = 0;
    let failed: unknown;
    const site: Site = {
      id: "guard",
      start: base,
      signedIn: (p) => p.locator("h1"),
      popups: [],
      moneyPages: /\/money/,
      async run(s) {
        await act(s.page).catch((e) => { failed = e; });
      },
    };
    await runContext(site, {
      service: site.id, inbox: join(work, "inbox"), balances: join(work, "balances.json"), today: TODAY,
      headed: false, monthly: false, waitMs: 3000, stepMs: 3000,
    }, () => chromium.launchPersistentContext(join(work, `profile-${reached.length}-${Object.keys(cases).indexOf(name)}`), {
      channel: process.env.CASHCAST_FETCH_CHROME ? undefined : "chrome",
      executablePath: process.env.CASHCAST_FETCH_CHROME || undefined,
      headless: true,
      args: ["--use-mock-keychain", "--password-store=basic"],
    }));
    assert.equal(failed, undefined, name);
    if (hits) reached.push(`${name}: ${hits}`);
  }
  assert.deepEqual(reached, []);
  assert.ok(safe > 0);
});

// The money addresses are our own list of likely paths, not seen on the banks.
// The download paths are the ones seen or used by each script.
const BANKS = [
  { site: td, host: "https://easyweb.td.com", download: ["/ui/ew/fs", "/waw/webui/acct/activity", "/waw/ezw/servlet/TransferInFromNorthStarServlet?x=1", "/waw/api/edelivery/estmt/documentlist?period=1"],
    money: ["/waw/ezw/servlet/ca.td.OCATransferInServlet", "/ui/ew/transfers", "/ui/ew/pay-bills?x=1", "/waw/webui/billpay/", "/waw/ezw/servlet/BillPaymentServlet", "/ui/ew/move-money"] },
  { site: cibc, host: "https://www.cibconline.cibc.com", download: ["/", "/ebm-resources/public/banking/cibc/client/web/index.html", "/download.html"],
    money: ["/transfers", "/pay-bill.html", "/bill-payments", "/move-money/start", "/etransfers", "/payments?x=1"] },
  { site: scotiabank, host: "https://secure.scotiabank.com", download: ["/my-accounts", "/my-accounts/chequing/1", "/my-accounts/credit-cards/1", "/my-accounts/api/statements?accountKey=k"],
    money: ["/transfers", "/payments/new", "/bills", "/money-transfer", "/interac", "/send-money"] },
  { site: paypal, host: "https://www.paypal.com", download: ["/myaccount/summary", "/reports/dlog", "/signin"],
    money: ["/myaccount/transfer", "/myaccount/transfer/homepage", "/sendmoney", "/myaccount/money", "/invoice/payments", "/pay"] },
];

test("every bank blocks transfer, payment, bill and move-money pages, never its download pages", () => {
  for (const { site, host, download, money } of BANKS) {
    assert.ok(site.moneyPages, `${site.id} has no list`);
    for (const p of money) assert.ok(site.moneyPages.test(host + p), `${site.id} lets ${p} pass`);
    for (const p of download) assert.ok(!site.moneyPages.test(host + p), `${site.id} blocks ${p}`);
  }
});

test("each bank's download still works with its list on", async () => {
  for (const [site, files] of [[td, fx.td(true)], [cibc, fx.cibc()], [scotiabank, fx.scotiabank()], [paypal, fx.paypal()]] as const) {
    const r = await run(site, files, { stepMs: 8000 });
    assert.equal(r.result.status, "ok", `${site.id} ${JSON.stringify(r.result)}`);
    assert.ok((await ls(r.inbox)).length > 0, site.id);
  }
});

test("td: only the named account link is clicked, never the other links of a row", async () => {
  const files = fx.td(true);
  const home = "easyweb.td.com/index.html";
  files[home] = String(files[home]).replaceAll("<span>", `<a href="/extra.html">Pay now</a><span>`)
    .replaceAll('<div role="cell"></div></div>', '<div role="cell"><a href="/extra.html">Move money</a></div></div>');
  files["easyweb.td.com/extra.html"] = "<!doctype html><p>CANARY-PAGE</p>";
  const r = await run(td, files, { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
});
