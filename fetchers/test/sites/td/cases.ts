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
    // The summary layout also downloads each account's activity (since the last statement); the first account has none.
    assert.deepEqual(await ls(r.inbox), summary
      ? [`td-activity-2-${D}.qfx`, `td-all-accounts-${D}.qfx`]
      : [`td-all-accounts-${D}.qfx`]);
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
  assert.equal((await ls(r.inbox)).length, 2);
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
  assert.equal((await ls(r.inbox)).length, 2);
});

test("td: a card page that never loads is skipped; the other files are kept", async () => {
  const files = td(true);
  const path = "easyweb.td.com/index.html";
  // The card link opens a page with no rows and no Download button (the legacy servlet stall).
  files[path] = String(files[path]).replace('href="/card.html"', 'href="/stall.html"');
  files["easyweb.td.com/stall.html"] = "<!doctype html><html><body><p>.</p></body></html>";
  const started = Date.now();
  const r = await run(SITES.td, files, { stepMs: 1500 });
  // The skip stays visible: the other files are kept, but the run never says "ok".
  assert.equal(r.result.status, "stopped", JSON.stringify(r.result));
  assert.equal(r.result.reason, "drift");
  assert.equal(r.result.step, "download activity 2");
  assert.deepEqual(await ls(r.inbox), [`td-all-accounts-${D}.qfx`]);
  assert.ok(Date.now() - started < 30_000, "a stall must not hold the run");
});

test("td: an empty account goes back goes back by address when no My Accounts link shows", async () => {
  const files = td(true);
  const path = "easyweb.td.com/empty.html";
  files[path] = String(files[path]).replace('<a href="/index.html">', '<a href="/index.html" hidden>');
  const r = await run(SITES.td, files, { stepMs: 3000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
});

test("td: ask once more when no file starts", async () => {
  const files = td(true);
  const path = "easyweb.td.com/card.html";
  // The first Download in the dialog starts nothing; the second one does.
  files[path] = String(files[path]).replace(
    "if (window.q && window.p) location.href='/act.qfx'",
    "if (window.q && window.p) { if (sessionStorage.asked) location.href='/act.qfx'; sessionStorage.asked=1 }",
  );
  const r = await run(SITES.td, files, { stepMs: 3000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`td-activity-2-${D}.qfx`, `td-all-accounts-${D}.qfx`]);
});

test("td: our tab never opens a page that moves money, even when the bank's page asks", async () => {
  const files = td(true);
  const path = "easyweb.td.com/card.html";
  files[path] = String(files[path]).replace("<p>", `<script>addEventListener("load", () => { location.href = "/OCATransferInServlet.html" })</script><p>`);
  files["easyweb.td.com/OCATransferInServlet.html"] = "<!doctype html><html><body><p>CANARY-TRANSFER-FORM</p></body></html>";
  const r = await run(SITES.td, files, { stepMs: 3000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`td-activity-2-${D}.qfx`, `td-all-accounts-${D}.qfx`]);
});

test("td: the card's download dialog is picked by its selects, not the first dialog", async () => {
  const files = td(true);
  const path = "easyweb.td.com/card.html";
  files[path] = String(files[path]).replace("<p>",
    `<div role="dialog" aria-label="Pay Balance, with a download note"><button type="button" onclick="location.href='/nope.html'">Download later</button></div><p>`);
  const r = await run(SITES.td, files, { stepMs: 3000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
});

test("td: a saved account is not downloaded again when the way back stalls", async () => {
  const files = td(true);
  const path = "easyweb.td.com/card.html";
  files[path] = String(files[path]).replace('<button type="button" onclick="this.parentElement.hidden=true">Close</button>', "");
  const r = await run(SITES.td, files, { stepMs: 3000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`td-activity-2-${D}.qfx`, `td-all-accounts-${D}.qfx`]);
});

for (const [name, script] of [
  ["a popup of our own tab", `window.open("/OCATransferInServlet.html")`],
  ["a frame of the page", `document.body.insertAdjacentHTML("beforeend", '<iframe src="/OCATransferInServlet.html"></iframe>')`],
] as const) {
  test(`td: ${name} never loads a page that moves money`, async (t) => {
    const files = td(true);
    const path = "easyweb.td.com/card.html";
    files[path] = String(files[path]).replace("<p>", `<script>addEventListener("load", () => { ${script} })</script><p>`);
    files["easyweb.td.com/OCATransferInServlet.html"] = "<!doctype html><html><body><p>CANARY-TRANSFER-FORM</p></body></html>";
    const said: string[] = [];
    const write = process.stderr.write.bind(process.stderr);
    t.mock.method(process.stderr, "write", (m: string) => (said.push(String(m)), write(m)));
    const r = await run(SITES.td, files, { stepMs: 3000 });
    assert.equal(r.result.status, "ok", JSON.stringify(r.result));
    assert.match(said.join(""), /blocked a page that moves money/);
  });
}

test("td: a card link that goes straight to a money page is a gap at once", async (t) => {
  const files = td(true);
  const path = "easyweb.td.com/index.html";
  files[path] = String(files[path]).replace('href="/card.html"', 'href="/OCATransferInServlet.html"');
  files["easyweb.td.com/OCATransferInServlet.html"] = "<!doctype html><html><body><p>CANARY-TRANSFER-FORM</p></body></html>";
  const said: string[] = [];
  const write = process.stderr.write.bind(process.stderr);
  t.mock.method(process.stderr, "write", (m: string) => (said.push(String(m)), write(m)));
  const started = Date.now();
  const r = await run(SITES.td, files, { stepMs: 30_000 });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "money-word", "download activity 2"], JSON.stringify(r.result));
  // Still on My Accounts, whose own Download button must not be taken for the card's.
  assert.deepEqual(await ls(r.inbox), [`td-all-accounts-${D}.qfx`]);
  assert.equal(said.join("").match(/a control that names money was not clicked/g)?.length, 1, "no second try");
  assert.ok(Date.now() - started < 25_000, "no long wait");
});

test("td: the hand-over to the older card site passes the guard and the card page is waited for", async (t) => {
  const files = td(true);
  const path = "easyweb.td.com/index.html";
  files[path] = String(files[path]).replace('href="/card.html"', 'href="/waw/ezw/servlet/TransferInFromNorthStarServlet.html"');
  // The hand-over takes a moment and is not the card page yet, whatever it shows.
  files["easyweb.td.com/waw/ezw/servlet/TransferInFromNorthStarServlet.html"] =
    `<!doctype html><html><body><button type="button">Download</button><script>setTimeout(() => location.href = "/waw/webui/acct/card.html", 7000)</script></body></html>`;
  files["easyweb.td.com/waw/webui/acct/card.html"] = files["easyweb.td.com/card.html"]!;
  const said: string[] = [];
  const write = process.stderr.write.bind(process.stderr);
  t.mock.method(process.stderr, "write", (m: string) => (said.push(String(m)), write(m)));
  const r = await run(SITES.td, files, { stepMs: 15_000, headed: true, headless: true });
  // The card page's own Download opens a blocked address: a named gap, never clicked.
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "download activity 2"], JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`td-all-accounts-${D}.qfx`]);
  assert.match(said.join(""), /card rows since the last statement: not fetched \(TD opens a blocked address\)/);
  assert.doesNotMatch(said.join(""), /moves money/);
});
