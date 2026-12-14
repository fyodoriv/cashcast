// Each site script's happy path on a synthetic copy of its pages, built from
// the steps in connectors/playbooks/<service>.md. These prove the script and
// the adapter fit together; a real site's own words are checked on the
// owner's first headed run (docs/scripted-downloads-plan.md, "Phases").

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";
import { SITES } from "../src/sites/index.ts";
import { balances, ls, PDF, promoDialog, run } from "./helpers.ts";
import { casa, cibc, etrade, paypal, scotiabank, sunlife, td, wealthsimple } from "./site-fixtures.ts";

const D = "2026-12-06";

test("cibc: balances and one QFX per account, past a promotion", async () => {
  const r = await run(SITES.cibc, cibc());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`cibc-account-1-${D}.qfx`, `cibc-account-2-${D}.qfx`]);
  assert.deepEqual(await balances(r.balances), [
    { key: "7890", kind: "bank", amount: 100000 },
    { key: "1234", kind: "card", amount: 5025 },
  ]);
  assert.match(await readFile(join(r.inbox, `cibc-account-2-${D}.qfx`), "utf8"), /<ACCTID>0001234/);
});

for (const summary of [false, true]) {
  test(`td: balances and the all-accounts QFX (${summary ? "summary" : "overview"})`, async () => {
    const r = await run(SITES.td, td(summary));
    assert.equal(r.result.status, "ok", JSON.stringify(r.result));
    assert.deepEqual(await ls(r.inbox), [`td-all-accounts-${D}.qfx`]);
    assert.deepEqual(await balances(r.balances), [
      { key: "8901", kind: "bank", amount: 200000 },
      { key: "4321", kind: "card", amount: 7510 },
    ]);
  });
}

test("td: a signed-out page with a My Accounts heading stays at sign in", async () => {
  const files = td();
  files["easyweb.td.com/index.html"] = '<h1>My Accounts</h1><label>Password<input type="password"></label>';
  const r = await run(SITES.td, files);
  assert.equal(r.result.step, "sign in");
  assert.equal(r.result.status, "waiting");
  assert.deepEqual(await ls(r.inbox), []);
});

test("td: dismiss an offer alert but stop for an unfamiliar alert", async () => {
  for (const title of ["Special offer", "Security check"]) {
    const files = td(true);
    const path = "easyweb.td.com/index.html";
    const alert = promoDialog(title).replace('role="dialog"', 'role="alertdialog"');
    files[path] = String(files[path]).replace("</body>", alert + "</body>");
    const r = await run(SITES.td, files);
    if (title === "Special offer") {
      assert.equal(r.result.status, "ok", JSON.stringify(r.result));
    } else {
      assert.equal(r.result.reason, "unknown-popup");
      assert.deepEqual(await ls(r.inbox), []);
    }
  }
});

test("td: close the unnamed Radar offer without taking the offer", async () => {
  const files = td(true);
  const path = "easyweb.td.com/index.html";
  const offer = `<ezw-radar-container><div role="dialog">
    <a href="/unexpected">Accept</a>
    <a href="#" onclick="this.parentElement.remove();return false">Close</a>
  </div></ezw-radar-container>`;
  files[path] = String(files[path]).replace("</body>", offer + "</body>");
  const r = await run(SITES.td, files);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal((await ls(r.inbox)).length, 1);
});

test("td: monthly adds the newest e-statement of each account", async () => {
  const r = await run(SITES.td, td(), { monthly: true });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [
    `td-all-accounts-${D}.qfx`,
    `td-statement-1-2026-11-30-${D}.pdf`,
    `td-statement-2-2026-11-30-${D}.pdf`,
  ]);
  assert.deepEqual(await readFile(join(r.inbox, `td-statement-1-2026-11-30-${D}.pdf`)), PDF);
});

test("scotiabank: real clicks open each account and download its QFX", async () => {
  const r = await run(SITES.scotiabank, scotiabank());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`scotiabank-account-1-${D}.qfx`, `scotiabank-account-2-${D}.qfx`]);
  assert.deepEqual(await balances(r.balances), [
    { key: "3456", kind: "bank", amount: 1000 },
    { key: "1122", kind: "bank", amount: 1000 },
    { key: "6789", kind: "card", amount: -2000 },
  ]);
});

test("scotiabank: monthly adds statements and the Smart Investor blob PDF", async () => {
  const r = await run(SITES.scotiabank, scotiabank(), { monthly: true });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [
    `scotiabank-account-1-${D}.qfx`,
    `scotiabank-account-2-${D}.qfx`,
    `scotiabank-smart-investor-1-${D}.pdf`,
    `scotiabank-statement-1-2026-11-15-${D}.pdf`,
    `scotiabank-statement-2-2026-11-15-${D}.pdf`,
  ]);
});

test("wealthsimple: balances, investment totals and every account's CSV", async () => {
  const r = await run(SITES.wealthsimple, wealthsimple());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`wealthsimple-activity-1-${D}.csv`, `wealthsimple-activity-2-${D}.csv`]);
  assert.deepEqual(await balances(r.balances), [
    { key: "5678", kind: "bank", amount: 30000 },
    { key: "9012", kind: "card", amount: 4000 },
    { key: "TFSA", kind: "investment", amount: 100100 },
    { key: "Crypto", kind: "investment", amount: 200 },
    { key: "Personal", kind: "investment", amount: 500 },
  ]);
});

test("wealthsimple: dashboard with no account digits exports without guessing balances", async () => {
  const files = wealthsimple();
  files["my.wealthsimple.com/app/login.html"] = `<h1>Welcome CANARY-NAME</h1>
    <button aria-label="Add account"></button>
    <ul role="list"><li><span>Chequing</span><span>$8.00</span></li></ul>
    <a role="menuitem" aria-label="Activity" href="/app/activity">Activity</a>`;
  const r = await run(SITES.wealthsimple, files);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal((await ls(r.inbox)).length, 2);
  assert.deepEqual(await balances(r.balances), []);
});

test("wealthsimple: monthly adds the statement CSVs", async () => {
  const r = await run(SITES.wealthsimple, wealthsimple(), { monthly: true });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.ok((await ls(r.inbox)).includes(`wealthsimple-statement-1-${D}.csv`));
});

test("sunlife: member route bypasses the generic error at the host root", () => {
  assert.equal(new URL(SITES.sunlife.start).pathname, "/signin/mysunlife/home.wca");
});

test("sunlife: plan value and the history CSV built in the page", async () => {
  const r = await run(SITES.sunlife, sunlife());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`sunlife-history-${D}.csv`]);
  assert.deepEqual(await balances(r.balances), [{ key: "RRSP", kind: "investment", amount: 1234567 }]);
  const csv = await readFile(join(r.inbox, `sunlife-history-${D}.csv`), "utf8");
  assert.match(csv, /^Date,Plan,Transaction type,Fund name,Units,Unit price,Amount\n2026-11-02,/);
});

test("sunlife: monthly adds the newest statement", async () => {
  const r = await run(SITES.sunlife, sunlife(), { monthly: true });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.ok((await ls(r.inbox)).includes(`sunlife-statement-${D}.pdf`));
});

test("etrade: Benefit History and Gains & Losses spreadsheets", async () => {
  const r = await run(SITES.etrade, etrade());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`etrade-benefit-history-${D}.xlsx`, `etrade-gains-losses-${D}.xlsx`]);
  assert.equal(r.result.balances, 0);
});

test("etrade: monthly opens the statements ZIP into its PDFs", async () => {
  const r = await run(SITES.etrade, etrade(), { monthly: true });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual((await ls(r.inbox)).filter((f) => f.endsWith(".pdf")), [
    `etrade-statements-1-${D}.pdf`,
    `etrade-statements-2-${D}.pdf`,
  ]);
});

test("casa: the vault's BTC and the accounting CSV", async () => {
  const r = await run(SITES.casa, casa());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`casa-transactions-${D}.csv`]);
  assert.deepEqual(await balances(r.balances), [{ key: "BTC", kind: "crypto", amount: 12345678 }]);
});

test("paypal: requests the activity report and waits for it", async () => {
  const r = await run(SITES.paypal, paypal());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`paypal-activity-${D}.csv`]);
});

test("every service in SITES has a happy-path test here", () => {
  assert.deepEqual(Object.keys(SITES).sort(), ["casa", "cibc", "etrade", "paypal", "scotiabank", "sunlife", "td", "wealthsimple"]);
});

test("td: choose Quicken and select each group in Download Account Activity", async () => {
  const files = td(true);
  const path = "easyweb.td.com/index.html";
  files[path] = String(files[path]).replace(/<div role="dialog" aria-label="Download transactions"[^]*?<\/div>/,
    `<div role="dialog" id="dl" hidden>
      <h1>Download Account Activity</h1>
      <button role="combobox" aria-label="Download format" onclick="opt.hidden=false"></button>
      <button role="option" id="opt" hidden onclick="this.hidden=true;this.dataset.chosen='yes'">Quicken</button>
      <input type="checkbox" id="bank" aria-label="Select all">
      <input type="checkbox" id="cards" aria-label="Select all">
      <button onclick="if (opt.dataset.chosen && bank.checked && cards.checked) location.href='/all.qfx'">Download</button>
    </div>`);
  const r = await run(SITES.td, files);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal((await ls(r.inbox)).length, 1);
});

test("wealthsimple: Download activities lists accounts without account in their names", async () => {
  const files = wealthsimple();
  const path = "my.wealthsimple.com/app/activity.html";
  files[path] = String(files[path])
    .replace('>Export</button>', '>Download activities</button>')
    .replace('aria-label="Export activity"', '')
    .replace('id="ex" hidden>', `id="ex" hidden>
      <h2>Download activities</h2>
      <label><input type="radio" checked>CSV</label>
      <button onclick="this.hidden=true;document.getElementById('list').hidden=false">Next</button>
      <section id="list" hidden>`)
    .replace('Chequing account', 'Chequing').replace('TFSA account', 'TFSA')
    .replace('Download CSV</button>', 'Download CSV</button></section>');
  const r = await run(SITES.wealthsimple, files);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal((await ls(r.inbox)).length, 2);
});

test("cibc: grouped home and all available transactions use the Quicken menu", async () => {
  const files = cibc();
  const root = "www.cibconline.cibc.com/";
  files[root + "index.html"] = `<h2>DEPOSIT ACCOUNTS</h2><h3>Chequing</h3>
    <a href="/download.html">Download Transactions</a>`;
  files[root + "download.html"] = `<h1>DOWNLOAD TRANSACTIONS</h1>
    <label>Account:<select id="acct"><option value="empty">Choose an account</option>
    <option value="a1">Chequing</option><option value="a2">Visa</option></select></label>
    <label><input type="radio" id="range">All available</label>
    <label>Financial management software:<select id="fmt"><option>CSV</option><option>Quicken</option></select></label>
    <button onclick="if (range.checked && fmt.value==='Quicken') location.href='/export-'+acct.value+'.qfx'">Download Transactions</button>`;
  const r = await run(SITES.cibc, files);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal((await ls(r.inbox)).length, 2);
  assert.deepEqual(await balances(r.balances), []);
});
