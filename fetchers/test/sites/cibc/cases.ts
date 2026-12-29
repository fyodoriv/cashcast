import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";
import { SITES } from "../../../src/sites/index.ts";
import { balances, ls, run, TODAY as D } from "../../helpers.ts";
import { cibc } from "./fixture.ts";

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
