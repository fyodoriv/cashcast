import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";
import { SITES } from "../../../src/sites/index.ts";
import { balances, ls, PDF, promoDialog, run, TODAY as D } from "../../helpers.ts";
import { td } from "./fixture.ts";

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
    // An unfamiliar alert is never closed, even with only a close button.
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

// Seen 2026-12-20: notices with no usable name sat on My Accounts. One that
// holds only plain close buttons is dismissed. One with a form field or an
// Accept or Continue button is never closed: the run stops.
test("td: an unnamed notice with only close buttons is dismissed", async () => {
  const r = await run(SITES.td, withNotice(""));
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`td-all-accounts-${D}.qfx`]);
});

// Review 1220 #3: text alone decides. A security notice with only a Close
// button stops the run (the local model is off in tests).
test("td: a text-only security notice with only a close button is not closed", async () => {
  const r = await run(SITES.td, withNotice("", "Security check: your card was locked. CANARY-PAGE"));
  assert.equal(r.result.status, "stopped", JSON.stringify(r.result));
  assert.equal(r.result.reason, "unknown-popup");
  assert.deepEqual(await ls(r.inbox), []);
});

for (const extra of ["<button>Accept all</button>", "<button>Continue</button>", '<input type="checkbox">']) {
  test(`td: an unnamed notice with ${extra.slice(1, 6)} is not closed`, async () => {
    const r = await run(SITES.td, withNotice(extra));
    assert.equal(r.result.status, "stopped", JSON.stringify(r.result));
    assert.equal(r.result.reason, "unknown-popup");
    assert.deepEqual(await ls(r.inbox), []);
  });
}

function withNotice(extra: string, text = "Limited time: CANARY-PAGE") {
  const files = td(true);
  const path = "easyweb.td.com/index.html";
  const notice = `<div role="alertdialog" style="position:fixed;inset:0;background:#fff;z-index:9">
    <p>${text}</p>${extra}<button aria-label="Close" onclick="this.parentElement.remove()"></button></div>`;
  files[path] = String(files[path]).replace("</body>", notice + "</body>");
  return files;
}
