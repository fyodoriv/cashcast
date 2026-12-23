import assert from "node:assert/strict";
import { test } from "node:test";
import { SITES } from "../../../src/sites/index.ts";
import { balances, ls, run, TODAY as D } from "../../helpers.ts";
import { scotiabank, scotiabankCards, scotiabankEmptyAccount, scotiabankInvestment } from "./fixture.ts";

test("scotiabank: real clicks open each account and download its QFX", async () => {
  const r = await run(SITES.scotiabank, scotiabank());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`scotiabank-account-1-${D}.qfx`, `scotiabank-account-2-${D}.qfx`]);
  assert.deepEqual(await balances(r.balances), [
    { key: "3456", kind: "bank", amount: 1000 },
    { key: "1122", kind: "bank", amount: 1000 },
    { key: "6789", kind: "card", amount: 2000, signed: false },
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

test("scotiabank: account links without tables are opened; a gap stays visible", async () => {
  const r = await run(SITES.scotiabank, scotiabankCards(), { stepMs: 1500 });
  assert.equal(r.result.status, "stopped", JSON.stringify(r.result));
  assert.equal(r.result.step, "account 2");
  assert.equal(r.result.balances, 3, JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`scotiabank-account-1-${D}.qfx`, `scotiabank-account-3-${D}.qfx`]);
});

test("scotiabank: an account with nothing to download is not a gap", async () => {
  const r = await run(SITES.scotiabank, scotiabankEmptyAccount(), { stepMs: 2500 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`scotiabank-account-1-${D}.qfx`]);
});

test("scotiabank: an investment account has no export; the other accounts still download", async () => {
  const r = await run(SITES.scotiabank, scotiabankInvestment(), { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`scotiabank-account-2-${D}.qfx`]);
});

test("scotiabank: a pay link that shows last four digits is not opened as an account", async () => {
  const files = scotiabankCards();
  const home = "www.scotiaonline.scotiabank.com/index.html";
  files[home] = String(files[home]).replace("<ul>", `<a href="/payments/new.html">Pay your card ( 4321 )</a><ul>`);
  files["www.scotiaonline.scotiabank.com/payments/new.html"] = "<!doctype html><html><body><p>CANARY-PAY-FORM</p></body></html>";
  const r = await run(SITES.scotiabank, files, { stepMs: 3000 });
  // Accounts 1 and 3 of the list: the pay link is not counted as an account.
  assert.deepEqual(await ls(r.inbox), [`scotiabank-account-1-${D}.qfx`, `scotiabank-account-3-${D}.qfx`], JSON.stringify(r.result));
});

test("scotiabank: accounts are counted only once the list stops growing", async () => {
  const files = scotiabank();
  const home = "www.scotiaonline.scotiabank.com/index.html";
  // The second account draws after the first, as behind the grey placeholders.
  files[home] = String(files[home]).replace("</body>", `<script>
    const late = document.querySelector('a[href*="a2.html"]'), at = late.nextSibling;
    late.remove(); setTimeout(() => at.parentNode.insertBefore(late, at), 700);</script></body>`);
  const r = await run(SITES.scotiabank, files, { stepMs: 6000 });
  assert.equal(r.result.files.length, 2, JSON.stringify(r.result));
});

test("scotiabank: an investment link that opens the other site is named and left", async () => {
  const files = scotiabank();
  const home = "www.scotiaonline.scotiabank.com/index.html";
  files[home] = String(files[home]).replace('<a href="/si.html">',
    '<a data-trusted href="https://smart-investor-digital.scotiabank.com/dashboard.html">Open account invest</a><a href="/si.html">');
  files["smart-investor-digital.scotiabank.com/dashboard.html"] = "<!doctype html><html><body><h1>Dashboard</h1></body></html>";
  const r = await run(SITES.scotiabank, files, { stepMs: 6000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal(r.result.files.length, 2);
});

test("scotiabank: the new account rows give balances; investment rows are not opened", async () => {
  const files = scotiabank();
  const h = "www.scotiaonline.scotiabank.com";
  const row = (href: string, four: string, amount: string) =>
    `<li><a data-trusted href="${href}"><div><p>CANARY-ACCOUNT</p><span>(</span> <span>${four}</span> <span>)</span></div><p>Chequing</p><p>${amount}</p><div>CAD</div></a></li>`
      .replace(`<span>(</span> <span>${four}</span> <span>)</span>`, `<p><span>(</span><span>${four}</span><span>)</span></p>`);
  files[`${h}/index.html`] = String(files[`${h}/index.html`]).replace(/<h1>Accounts<\/h1>[\s\S]*<a href="\/si.html">Smart Investor RRSP<\/a>/,
    `<h1>Accounts</h1><ul>${row("/my-accounts/chequing/k1.html?accountKey=S1", "3456", "$10.00")}${row("/my-accounts/savings/k2.html?accountKey=S2", "1122", "$1,010.00")}${
      row("/my-accounts/investment/k5.html", "5555", "$7.00")}${row("https://wealthmanagement.scotiabank.com/wmaccount/overview/k6", "6666", "$8.00")}</ul>`);
  files[`${h}/my-accounts/chequing/k1.html`] = files[`${h}/my-accounts/chequing/a1.html`]!;
  files[`${h}/my-accounts/savings/k2.html`] = files[`${h}/my-accounts/chequing/a2.html`]!;
  const r = await run(SITES.scotiabank, files, { stepMs: 5000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal(r.result.files.length, 2);
  assert.deepEqual(await balances(r.balances), [
    { key: "3456", kind: "bank", amount: 1000 },
    { key: "1122", kind: "bank", amount: 101000 },
  ]);
});

test("scotiabank: a page that never goes idle, and an empty account, cost seconds, not minutes", async () => {
  const files = scotiabankEmptyAccount();
  for (const n of [1, 2]) {
    const page = `www.scotiaonline.scotiabank.com/my-accounts/chequing/a${n}.html`;
    files[page] = String(files[page]).replace("</body>", `<script>setInterval(() => fetch("/ping").catch(() => {}), 100)</script></body>`);
  }
  const started = Date.now();
  const r = await run(SITES.scotiabank, files, { stepMs: 60_000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.ok(Date.now() - started < 45_000, `took ${Date.now() - started} ms`);
});
