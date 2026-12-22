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
import { html, ls, run, TODAY } from "./helpers.ts";
import { MONEY_PAGES } from "../src/money-guard.ts";
import * as fx from "./site-fixtures.ts";
import { scotiabank as scotiabankPages, scotiabankCards } from "./sites/scotiabank/fixture.ts";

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

test("td: a second link in a wrapper of the name cell is not clicked", async () => {
  const files = fx.td(true);
  const home = "easyweb.td.com/index.html";
  files[home] = String(files[home]).replaceAll("</span></div>", `</span><div><a href="/extra.html">More</a></div></div>`);
  files["easyweb.td.com/extra.html"] = "<!doctype html><p>CANARY-PAGE</p>";
  const r = await run(td, files, { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
});

test("scotiabank: a near-match control is never used for the account, statement or Quicken", async () => {
  const files = scotiabankPages();
  const h = "www.scotiaonline.scotiabank.com";
  const edit = (path: string, from: string, to: string) => {
    assert.ok(String(files[path]).includes(from), path);
    files[path] = String(files[path]).replace(from, to);
  };
  // Each decoy comes first, so a looser name would take it.
  edit(`${h}/index.html`, '<a data-trusted href="/my-accounts/chequing/a1.html', '<a href="/decoy-account.html">From Chequing (1234)</a><a data-trusted href="/my-accounts/chequing/a1.html');
  edit(`${h}/si.html`, '<a href="#" id="st">', '<a href="/decoy-statement.html">Paperless statement settings</a><a href="#" id="st">');
  for (const n of [1, 2]) {
    edit(`${h}/my-accounts/chequing/a${n}.html`, "</h1>", `</h1><button type="button" onclick="location.href='/decoy-quicken.html'">Set up Quicken sync</button>`);
  }
  for (const d of ["account", "statement", "quicken"]) files[`${h}/decoy-${d}.html`] = html("<h1>CANARY-PAGE</h1>");
  const asked: string[] = [];
  const watched: Site = { ...scotiabank, async run(s) { s.page.on("request", (r) => asked.push(new URL(r.url()).pathname)); await scotiabank.run(s); } };
  const r = await run(watched, files, { stepMs: 8000, monthly: true });
  assert.deepEqual(asked.filter((a) => a.includes("decoy")), [], JSON.stringify(r.result));
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  // The "Download" menu layout, where the Quicken control is picked by name.
  const menu = scotiabankCards();
  menu[`${h}/decoy-quicken.html`] = html("<h1>CANARY-PAGE</h1>");
  for (const n of [1, 2]) {
    const page = `${h}/my-accounts/chequing/a${n}.html`;
    menu[page] = String(menu[page]).replace("</h1>", `</h1><button type="button" onclick="location.href='/decoy-quicken.html'">Set up Quicken sync</button>`);
  }
  const m = await run(watched, menu, { stepMs: 5000 });
  assert.deepEqual(asked.filter((a) => a.includes("decoy")), [], JSON.stringify(m.result));
  assert.equal(m.result.files.length, 2, JSON.stringify(m.result));
});

/** What the run printed for the person. */
function heard(t: import("node:test").TestContext): () => string {
  const said: string[] = [];
  const write = process.stderr.write.bind(process.stderr);
  t.mock.method(process.stderr, "write", (m: string) => (said.push(String(m)), write(m)));
  return () => said.join("");
}

test("an account skipped for a money word in its name is reported as that", async (t) => {
  const files = scotiabankCards();
  const home = "www.scotiaonline.scotiabank.com/index.html";
  files[home] = String(files[home]).replace("CANARY-ACCOUNT", "CANARY-NAME Bill fund");
  const said = heard(t);
  const r = await run(scotiabank, files, { stepMs: 2500 });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "money-word", "account 1"], JSON.stringify(r.result));
  assert.equal(r.result.balances, 3);
  assert.match(said(), /^cashcast-fetch: scotiabank: a control that names money was not clicked$/m);
  assert.doesNotMatch(said(), /CANARY-NAME|Bill fund/);
});

test("a file Chrome saved itself is said by the script too", async (t) => {
  const said = heard(t);
  const site: Site = {
    id: "guard", start: "https://bank.test/", signedIn: (p) => p.locator("h1"), popups: [],
    async run(s) { s.fileSource = { on: () => () => {}, leaked: () => true }; },
  };
  const r = await run(site, { "bank.test/index.html": html("<h1>Home</h1>") });
  assert.equal(r.result.reason, "in-downloads");
  assert.match(said(), /^cashcast-fetch: guard: a file from this bank may be in your Downloads folder$/m);
});

/** A run whose one step clicks `#a` on a page holding `body`. */
async function clickRun(body: string) {
  let clicked = false;
  const site: Site = {
    id: "guard",
    start: "https://bank.test/",
    signedIn: (p) => p.locator("h1"),
    popups: [],
    moneyPages: MONEY_PAGES,
    async run(s) {
      await s.step("click", async () => {
        await s.click(s.page.locator("#a"));
        clicked = true;
      });
      await s.step("click again", async () => s.click(s.page.locator("h1")));
    },
  };
  const r = await run(site, {
    "bank.test/index.html": html(`<h1>Home</h1>${body}`),
    "bank.test/ok.html": html("<h1>ok</h1>"),
  }, { stepMs: 4000 });
  return { ...r.result, clicked };
}

test("a control that names money is never clicked", async () => {
  for (const [name, body] of Object.entries({
    text: `<a id="a" href="/ok.html">Pay your card</a>`,
    label: `<button id="a" aria-label="Send money">x</button>`,
    href: `<a id="a" href="/payments/new.html">Chequing</a>`,
    "e-transfer": `<button id="a">Interac e-Transfer</button>`,
  })) {
    const r = await clickRun(body);
    assert.equal(r.clicked, false, name);
    assert.equal(r.status, "stopped", name);
  }
});

test("a known download path and a plain word are clicked", async () => {
  for (const body of [`<a id="a" href="/waw/ezw/servlet/TransferInFromNorthStarServlet">Cash Back Visa</a>`, `<a id="a" href="/ok.html">PayPal statement, billing period</a>`]) {
    const r = await clickRun(body);
    assert.equal(r.clicked, true, body);
  }
});

test("a move to a money address without a page load stops the bank", async (t) => {
  const said = heard(t);
  for (const move of [`history.pushState({}, "", "/transfers")`, `location.hash = "#/pay-bills"`]) {
    const r = await clickRun(`<button id="a" onclick='${move}'>Accounts</button>`);
    assert.deepEqual([r.status, r.reason, r.step], ["stopped", "money-page", "money page"], move);
  }
  assert.match(said(), /^cashcast-fetch: guard: the tab reached a page that moves money, so this bank was stopped$/m);
});

const PASS = { from: /^https:\/\/bank\.test\/card\.html$/, to: /^https:\/\/bank\.test\/OCATransferInServlet$/ };

/** Runs `act` on a page with an armed or spent pass; returns what was blocked. */
async function passRun(act: (s: import("../src/site.ts").Session, go: (path: string) => Promise<void>) => Promise<void>) {
  const seen = { blocked: 0, at: [] as string[] };
  const site: Site = {
    id: "guard",
    start: "https://bank.test/",
    signedIn: (p) => p.locator("h1"),
    popups: [],
    moneyPages: /OCATransferInServlet|\/money/,
    async run(s) {
      const go = async (path: string) => {
        await s.page.evaluate((to) => { location.href = to; }, path);
        await s.page.waitForTimeout(600);
        seen.at.push(new URL(s.page.url()).pathname);
      };
      await act(s, go);
      seen.blocked = s.moneyBlocked;
    },
  };
  const r = await run(site, {
    "bank.test/index.html": html("<h1>Home</h1>"),
    "bank.test/card.html": html("<h1>Card</h1>"),
    "bank.test/OCATransferInServlet.html": html("<h1>Servlet</h1>"),
    "bank.test/money.html": html("<h1>Money</h1>"),
  });
  return { ...seen, result: r.result };
}

test("the one-time pass opens its address once, from its page, in the top frame", async () => {
  const r = await passRun(async (s, go) => {
    await go("/card.html");
    await s.onePass(PASS.from, PASS.to, async () => {
      await go("/money.html");
      await go("/OCATransferInServlet");
      await go("/card.html");
      await go("/OCATransferInServlet");
    });
  });
  assert.deepEqual(r.at, ["/card.html", "/card.html", "/OCATransferInServlet", "/card.html", "/card.html"]);
  assert.equal(r.blocked, 2);
});

test("the pass is not usable from another page or in a frame", async () => {
  const r = await passRun(async (s, go) => {
    await s.onePass(PASS.from, PASS.to, async () => {
      await go("/OCATransferInServlet");
      await go("/card.html");
      await s.page.evaluate(() => document.body.insertAdjacentHTML("beforeend", '<iframe src="/OCATransferInServlet"></iframe>'));
      await s.page.waitForTimeout(600);
      assert.equal(s.page.frames().filter((f) => f.url().endsWith("Servlet")).length, 0);
    });
  });
  assert.deepEqual(r.at, ["/", "/card.html"]);
  assert.equal(r.blocked, 2);
});

test("the pass is refused to a pop-up and gone after an error", async () => {
  const r = await passRun(async (s, go) => {
    await go("/card.html");
    await s.onePass(PASS.from, PASS.to, async () => {
      const popup = { frame: () => ({}), url: () => "https://bank.test/OCATransferInServlet" };
      assert.equal(s.admit(popup as never), false);
    });
    await assert.rejects(s.onePass(PASS.from, PASS.to, async () => { throw new Error("boom"); }));
    await go("/OCATransferInServlet");
  });
  assert.deepEqual(r.at, ["/card.html", "/card.html"]);
  assert.equal(r.blocked, 1);
});

test("a redirect from the passed address to another money address is still blocked", async (t) => {
  let hits = 0;
  let passed = 0;
  const server = createServer((req, res) => {
    const path = req.url!.split("?")[0];
    if (path === "/money") hits++;
    if (path === "/OCATransferInServlet") {
      passed++;
      return void res.writeHead(302, { location: "/money" }).end();
    }
    res.setHeader("content-type", "text/html");
    res.end(`<h1>${path}</h1>`);
  });
  await new Promise<void>((r) => server.listen(0, "127.0.0.1", r));
  t.after(() => server.close());
  const base = `http://127.0.0.1:${(server.address() as { port: number }).port}`;
  const work = await mkdtemp(join(tmpdir(), "cashcast-pass-"));
  t.after(() => rm(work, { recursive: true, force: true }));
  const site: Site = {
    id: "guard",
    start: `${base}/card`,
    signedIn: (p) => p.locator("h1"),
    popups: [],
    moneyPages: /OCATransferInServlet|\/money/,
    async run(s) {
      await s.onePass(/\/card$/, /\/OCATransferInServlet$/, async () => {
        await s.page.evaluate(() => { location.href = "/OCATransferInServlet"; });
        await s.page.waitForTimeout(800);
      });
    },
  };
  await runContext(site, {
    service: site.id, inbox: join(work, "inbox"), balances: join(work, "balances.json"), today: TODAY,
    headed: false, monthly: false, waitMs: 3000, stepMs: 3000,
  }, () => chromium.launchPersistentContext(join(work, "profile"), {
    channel: process.env.CASHCAST_FETCH_CHROME ? undefined : "chrome",
    executablePath: process.env.CASHCAST_FETCH_CHROME || undefined,
    headless: true,
    args: ["--use-mock-keychain", "--password-store=basic"],
  }));
  assert.deepEqual([passed, hits], [1, 0]);
});

test("after the pass, a hash move, a history move and a reload on that address are all refused", async () => {
  for (const [move, reached] of [
    [`location.hash = "pay"`, true],
    [`history.pushState(null, "", "/OCATransferInServlet?again=1")`, true],
    [`location.reload()`, false],
  ] as const) {
    const r = await passRun(async (s, go) => {
      await go("/card.html");
      await s.onePass(PASS.from, PASS.to, () => go("/OCATransferInServlet"));
      s.checkAddress();
      await s.page.evaluate((js) => { setTimeout(js, 0); }, move);
      await s.page.waitForTimeout(600);
      if (reached) assert.throws(() => s.checkAddress(), /money page/, move);
      else assert.equal(s.moneyBlocked, 1, move);
    });
    assert.ok(r.result, move);
  }
});

test("a pass used once stays gone when the page was left, even back at that address", async () => {
  await passRun(async (s, go) => {
    await go("/card.html");
    await s.onePass(PASS.from, PASS.to, () => go("/OCATransferInServlet"));
    await go("/card.html");
    assert.equal(s.passed, undefined);
  });
});
