import assert from "node:assert/strict";
import { test } from "node:test";
import { SITES } from "../../../src/sites/index.ts";
import { balances, ls, run, TODAY as D } from "../../helpers.ts";
import { wealthsimple } from "./fixture.ts";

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

// Seen 2026-12-20 (by hand): Download activities opens a dialog with a CSV radio,
// a "Select period" list (default Last 3 months) and Next; step two lists the
// accounts. Files arrive only when the period was set to Last 12 months.
function periodDialog() {
  const files = wealthsimple();
  const path = "my.wealthsimple.com/app/activity.html";
  files[path] = String(files[path])
    .replace(">Export</button>", ">Download activities</button>")
    .replace('aria-label="Export activity"', "")
    .replace(
      'id="ex" hidden>',
      `id="ex" hidden>
      <h2>Download activities</h2>
      <label><input type="radio" name="f" checked>CSV</label><label><input type="radio" name="f">PDF</label>
      <button type="button" role="combobox" aria-label="Select period" id="per" onclick="document.getElementById('opts').hidden=false">Last 3 months</button>
      <div role="listbox" id="opts" hidden>
        <div role="option" onclick="var b=document.getElementById('per');b.textContent='Last 12 months';document.getElementById('opts').hidden=true">Last 12 months</div>
      </div>
      <button type="button" onclick="this.hidden=true;document.getElementById('list').hidden=false">Next</button>
      <section id="list" hidden>`,
    )
    .replace("Chequing account", "Chequing").replace("TFSA account", "TFSA")
    .replace("Download CSV</button>", "Download CSV</button></section>")
    .replace('if (!document.getElementById("all").checked) return;',
      'if (!document.getElementById("all").checked || document.getElementById("per").textContent !== "Last 12 months") return;');
  return files;
}

test("wealthsimple: the period list is set to Last 12 months before Next", async () => {
  const r = await run(SITES.wealthsimple, periodDialog());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal((await ls(r.inbox)).length, 2);
});

test("wealthsimple: a stop after the click names the second export step", async () => {
  const files = periodDialog();
  const path = "my.wealthsimple.com/app/activity.html";
  files[path] = String(files[path]).replace(">Next</button>", ">Continue later</button>");
  const r = await run(SITES.wealthsimple, files);
  assert.equal(r.result.status, "stopped", JSON.stringify(r.result));
  assert.equal(r.result.step, "export dialog");
});

// By hand 2026-12-20: with All accounts ticked the site gave one combined CSV,
// not one file per account. One file is enough; more are collected if they come.
test("wealthsimple: one combined CSV for three accounts completes the export", async () => {
  const files = periodDialog();
  const path = "my.wealthsimple.com/app/activity.html";
  files[path] = String(files[path])
    .replace('<button type="button" id="go">', '<label><input type="checkbox">CANARY-NAME Savings</label><button type="button" id="go">')
    .replace('["exp-1.csv", "exp-2.csv"]', '["exp-1.csv"]');
  const r = await run(SITES.wealthsimple, files);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`wealthsimple-activity-1-${D}.csv`]);
});
