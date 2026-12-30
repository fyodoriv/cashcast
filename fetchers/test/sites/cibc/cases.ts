import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";
import { SITES } from "../../../src/sites/index.ts";
import { balances, ls, run, TODAY as D } from "../../helpers.ts";
import { cibc, compactRow } from "./fixture.ts";

test("cibc: balances and one QFX per account, past a promotion", async () => {
  const r = await run(SITES.cibc, cibc());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`cibc-account-1-${D}.qfx`, `cibc-account-2-${D}.qfx`]);
  assert.deepEqual(await balances(r.balances), [
    { key: "7890", kind: "bank", amount: 100000 },
    { key: "1234", kind: "card", amount: 5025, signed: false },
  ]);
  assert.match(await readFile(join(r.inbox, `cibc-account-2-${D}.qfx`), "utf8"), /<ACCTID>0001234/);
});

for (const delay of [0, 450]) {
  test(`cibc: wait for each grouped account to load the Quicken menu (delay ${delay} ms)`, async () => {
    const files = cibc();
    const root = "www.cibconline.cibc.com/";
    files[root + "index.html"] = `<h2>DEPOSIT ACCOUNTS</h2><h3>Chequing CANARY-ACCOUNT 7890</h3>
      <a href="/download.html">Download Transactions</a>`;
    files[root + "download.html"] = `<h1>DOWNLOAD TRANSACTIONS</h1>
      <label>Account:<select id="acct" onchange="controls.hidden=true; if (${delay}) setTimeout(() => controls.hidden=false, ${delay}); else controls.hidden=false"><option value="empty">Choose an account</option>
      <option value="a1">Chequing</option><option value="a2">Visa</option></select></label>
      <div id="controls" hidden><label><input type="radio" id="range">All available</label>
      <label>Financial management software:<select id="fmt"><option>CSV</option><option>Quicken</option></select></label>
      <button onclick="if (range.checked && fmt.value==='Quicken') location.href='/export-'+acct.value+'.qfx'">Download Transactions</button></div>`;
    const r = await run(SITES.cibc, files);
    assert.equal(r.result.status, "ok", JSON.stringify(r.result));
    assert.equal((await ls(r.inbox)).length, 2);
    assert.match(await readFile(join(r.inbox, `cibc-account-1-${D}.qfx`), "utf8"), /<ACCTID>0007890/);
    assert.match(await readFile(join(r.inbox, `cibc-account-2-${D}.qfx`), "utf8"), /<ACCTID>0001234/);
    assert.deepEqual(await balances(r.balances), []);
    const outline = await readFile(join(r.shapes, `cibc-${D}-read-balances.txt`), "utf8");
    assert.match(outline, /h3 /);
    assert.doesNotMatch(outline, /CANARY|7890/);
  });
}

test("cibc: grouped balances stay with their own account when the download order differs", async () => {
  const files = cibc();
  files["www.cibconline.cibc.com/index.html"] = `
    <h2>Deposit accounts</h2>
    <section><h3>Dividend Visa CANARY **** 1234</h3>
      <dl><dt>Available credit</dt><dd>$650.00</dd><dt>Current balance</dt><dd>$50.25</dd></dl>
    </section>
    <article><h3>Chequing CANARY 01-23456 7890</h3>
      <p>Balance</p><p>$1,000.00</p><p>Available balance</p><p>$999.00</p>
    </article>
    <div role="region"><div><h3><a href="/old">Savings 5678</a></h3></div><span>Balance</span><p>$42.00</p></div>
    <a href="/download.html">Download transactions</a>`;
  const r = await run(SITES.cibc, files);
  assert.equal((await ls(r.inbox)).length, 2);
  assert.deepEqual(await balances(r.balances), [
    { key: "1234", kind: "card", amount: 5025, signed: false },
    { key: "7890", kind: "bank", amount: 100000 },
    { key: "5678", kind: "bank", amount: 4200 },
  ]);
});

test("cibc: grouped balances reject repeated keys, shared amounts and ambiguous account labels", async () => {
  const files = cibc();
  files["www.cibconline.cibc.com/index.html"] = `
    <h2>Deposit accounts</h2>
    <ul><li><h3>Chequing 7890</h3><p>Balance</p><p>$100.00</p></li>
        <li><h3>Savings 7890</h3><p>Balance</p><p>$100.00</p></li></ul>
    <section><h3>Visa 1234</h3><h3>Visa 9876</h3><p>Current balance</p><p>$20.00</p></section>
    <section><h3>Visa 0012</h3><p>Current balance</p><p>$20.00 $30.00</p></section>
    <section><h3>Visa 2345</h3><p>Available credit</p><p>$99.00</p></section>
    <section><h3>Visa 3456</h3><p>Balance</p><p>$50.00 USD</p></section>
    <a href="/download.html">Download transactions</a>`;
  const r = await run(SITES.cibc, files);
  assert.equal((await ls(r.inbox)).length, 2);
  assert.deepEqual(await balances(r.balances), []);
});

test("cibc: reject foreign currencies and balances owned by a nested account", async () => {
  const files = cibc();
  files["www.cibconline.cibc.com/index.html"] = `
    <h2>Deposit accounts</h2>
    <section><h3>Visa 1234</h3><article><h4>Savings</h4><p>Balance</p><p>$10.00</p></article></section>
    <section><h3>Visa 2345</h3><h4>Chequing</h4><p>Balance</p><p>$10.00</p></section>
    <section><h3>Visa 3456</h3><article><p>Balance</p><p>$10.00</p></article></section>
    <section><h3>U.S. Dollar Savings 7890</h3><p>Balance</p><p>$10.00</p></section>
    <section><h3>US$ Savings 8901</h3><p>Balance</p><p>$10.00</p></section>
    <section><h3>USD Chequing 9012</h3><p>Balance</p><p>$10.00</p></section>
    <a href="/download.html">Download transactions</a>`;
  const r = await run(SITES.cibc, files);
  assert.deepEqual(await balances(r.balances), []);
  assert.equal((await ls(r.inbox)).length, 2);
});

test("cibc: delayed grouped current balance after another account is ready", async () => {
  const files = cibc();
  files["www.cibconline.cibc.com/index.html"] = `
    <h2>Deposit accounts</h2>
    <section><h3>Chequing 7890</h3><p>Balance</p><p>$100.00</p></section>
    <section><h3>Visa 1234</h3>
    <p>Available credit</p><p>$999.00</p><p>Current balance</p><p id="total">Loading</p></section>
    <a href="/download.html">Download transactions</a>`;
  const r = await run({ ...SITES.cibc, async run(s) {
    // Start the delay after sign-in so browser startup cannot hide the race.
    await s.page.evaluate(() => { setTimeout(() => { document.getElementById("total")!.textContent = "$50.25"; }, 950); });
    await SITES.cibc.run(s);
  } }, files, { shapeDir: undefined });
  assert.deepEqual(await balances(r.balances), [
    { key: "7890", kind: "bank", amount: 10000 },
    { key: "1234", kind: "card", amount: 5025, signed: false },
  ]);
});

test("cibc: compact accounts read their own balance, never the group total or offer", async () => {
  const files = cibc();
  files["www.cibconline.cibc.com/index.html"] = `
    <div role="region"><div><h2>Deposit accounts</h2></div>
      ${compactRow("Savings", "00000-00-05678", "<p>$42.00</p>")}
      ${compactRow("Chequing", "00000-00-07890", "<p>$1,000.00</p>")}
      <div>Total <div>$1,042.00</div></div>
    </div>
    <div role="region"><div><h2>Credit cards</h2></div>
      ${compactRow("CANARY-NAME", "0000 0000 0000 1234", "<p>-$50.25</p>")}
      <a href="/offer">Up to $900.00</a>
    </div>
    <a href="/download.html">Download transactions</a>`;
  const r = await run(SITES.cibc, files);
  assert.equal((await ls(r.inbox)).length, 2);
  assert.deepEqual(await balances(r.balances), [
    { key: "5678", kind: "bank", amount: 4200 },
    { key: "7890", kind: "bank", amount: 100000 },
    { key: "1234", kind: "card", amount: 5025, signed: false },
  ]);
  const outline = await readFile(join(r.shapes, `cibc-${D}-read-balances.txt`), "utf8");
  assert.doesNotMatch(outline, /CANARY|1234|5678|7890/);
});

test("cibc: compact accounts reject ambiguous, hidden, nested and foreign balances", async () => {
  const files = cibc();
  files["www.cibconline.cibc.com/index.html"] = `
    <div role="region"><h2>Deposit accounts</h2>
      ${compactRow("Savings", "00000-00-05678", "<p>$42.00</p>")}
      ${compactRow("Chequing", "11111-11-15678", "<p>$39.00</p>")}
      ${compactRow("USD Savings", "00000-00-07890", "<p>$1,000.00</p>")}
      ${compactRow("Chequing", "00000-00-02345", "<p hidden>$75.00</p>")}
      ${compactRow("Chequing", "00000-00-03456", "<p>$10.00</p><p>$20.00</p>")}
      ${compactRow("Chequing", "00000-00-04567", "<p>Available credit</p><p>$20.00</p>")}
      ${compactRow("Chequing", "00000-00-06789", "<article><h3>Other</h3><p>$55.00</p></article>")}
      ${compactRow("Chequing", "00000-00-08901", "<p>$20.00 USD</p>")}
      ${compactRow("CANARY-NAME", "0000 0000 0000 1234", "<p>$50.25</p>")}
    </div>
    <a href="/download.html">Download transactions</a>`;
  const r = await run(SITES.cibc, files);
  assert.equal((await ls(r.inbox)).length, 2);
  assert.deepEqual(await balances(r.balances), []);
});
