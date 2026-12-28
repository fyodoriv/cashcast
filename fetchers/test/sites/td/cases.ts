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
      // Neither layout says owed or credit in a way we can trust: a size only, and the
      // download's sign decides.
      { key: "4321", kind: "card", amount: 7510, signed: false },
    ]);
  });
}

test("td: a summary card gives its size only, whatever sign the page prints", async () => {
  // A live run (2026-12-23) read a card in credit with the sign that meant debt.
  for (const printed of ["-$75.10", "$75.10"]) {
    const files = td(true);
    const path = "easyweb.td.com/index.html";
    files[path] = String(files[path]).replaceAll("-$75.10", printed);
    const r = await run(SITES.td, files);
    assert.deepEqual((await balances(r.balances))[1], { key: "4321", kind: "card", amount: 7510, signed: false });
  }
});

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

test("td: monthly opens Statements & Documents after a skipped activity and saves each account once", async () => {
  const files = td(true);
  files["easyweb.td.com/card.html"] = "<h1>Accounts</h1>";
  const r = await run(SITES.td, files, { monthly: true, stepMs: 1500 });
  assert.equal(r.result.step, "download activity 2", JSON.stringify(r.result));
  assert.equal(r.result.complete, true);
  assert.deepEqual(await ls(r.inbox), [
    `td-all-accounts-${D}.qfx`,
    `td-statement-1-2026-11-30-${D}.pdf`,
    `td-statement-2-2026-12-03-${D}.pdf`,
  ]);
  assert.deepEqual(await readFile(join(r.inbox, `td-statement-2-2026-12-03-${D}.pdf`)), PDF);
});

test("td: monthly chooses the newest date even when the oldest row comes first", async () => {
  const files = td(true);
  files["easyweb.td.com/card.html"] = files["easyweb.td.com/empty.html"];
  const docs = "easyweb.td.com/documents.html";
  files[docs] = String(files[docs]).replace("}, 180);", "docs.prepend(docs.lastElementChild); }, 180);");
  const r = await run(SITES.td, files, { monthly: true });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [
    `td-all-accounts-${D}.qfx`,
    `td-statement-1-2026-11-30-${D}.pdf`,
    `td-statement-2-2026-12-03-${D}.pdf`,
  ]);
});

test("td: monthly keeps the selected statement when rows move before opening", async () => {
  const files = td(true);
  files["easyweb.td.com/card.html"] = files["easyweb.td.com/empty.html"];
  const docs = "easyweb.td.com/documents.html";
  files[docs] = String(files[docs]).replace("}, 180);", `
    const old = document.createElement("div");
    old.hidden = true;
    old.setAttribute("role", "dialog");
    old.innerHTML = '<embed src="blob:old">';
    document.body.append(old);
    setTimeout(() => { docs.prepend(docs.lastElementChild); old.remove(); }, 500);
  }, 180);`);
  const r = await run(SITES.td, files, { monthly: true });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [
    `td-all-accounts-${D}.qfx`,
    `td-statement-1-2026-11-30-${D}.pdf`,
    `td-statement-2-2026-12-03-${D}.pdf`,
  ]);
});

for (const [scenario, date] of [["an invalid date", "Feb 31, 2026"], ["a tie for the latest date", "Nov 30, 2026"]]) {
  test(`td: monthly refuses to guess the newest statement with ${scenario}`, async () => {
    const files = td(true);
    files["easyweb.td.com/card.html"] = files["easyweb.td.com/empty.html"];
    const docs = "easyweb.td.com/documents.html";
    files[docs] = String(files[docs]).replace("Oct 1, 2026", date);
    const r = await run(SITES.td, files, { monthly: true });
    assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "statements for account 1"]);
    assert.deepEqual(await ls(r.inbox), [`td-all-accounts-${D}.qfx`]);
  });
}

test("td: monthly only downloads after the statement viewer loads a new document", async () => {
  const files = td(true);
  files["easyweb.td.com/card.html"] = files["easyweb.td.com/empty.html"];
  const docs = "easyweb.td.com/documents.html";
  files[docs] = String(files[docs]).replace("overlay.append(viewer);", "");
  const r = await run(SITES.td, files, { monthly: true, stepMs: 1500 });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "statements for account 1"]);
  assert.deepEqual(await ls(r.inbox), [`td-all-accounts-${D}.qfx`]);
});

test("td: monthly never saves a stale row from a different account", async () => {
  const files = td(true);
  files["easyweb.td.com/card.html"] = files["easyweb.td.com/empty.html"];
  const docs = "easyweb.td.com/documents.html";
  files[docs] = String(files[docs]).replace("choose(this, '4321'", "choose(this, '8901'");
  const r = await run(SITES.td, files, { monthly: true, stepMs: 1500 });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "statements for account 2"]);
  assert.deepEqual(await ls(r.inbox), [`td-all-accounts-${D}.qfx`, `td-statement-1-2026-11-30-${D}.pdf`]);
});

test("td: monthly accepts an explicit empty list and downloads the next account", async () => {
  const files = td(true);
  files["easyweb.td.com/card.html"] = files["easyweb.td.com/empty.html"];
  const docs = "easyweb.td.com/documents.html";
  files[docs] = String(files[docs]).replace("results.hidden = false;", `
    results.hidden = false;
    if (digits.endsWith("8901")) {
      results.insertAdjacentHTML("beforeend", "<p>No statements or documents to display</p>");
      return;
    }
    results.querySelector("p")?.remove();`);
  const r = await run(SITES.td, files, { monthly: true });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`td-all-accounts-${D}.qfx`, `td-statement-2-2026-12-03-${D}.pdf`]);
});

test("td: monthly stops when the account has no statement row or empty message", async () => {
  const files = td(true);
  files["easyweb.td.com/card.html"] = files["easyweb.td.com/empty.html"];
  const docs = "easyweb.td.com/documents.html";
  files[docs] = String(files[docs]).replace("results.hidden = false;", "results.hidden = false; return;");
  const r = await run(SITES.td, files, { monthly: true, stepMs: 1500 });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "statements for account 1"]);
  assert.deepEqual(await ls(r.inbox), [`td-all-accounts-${D}.qfx`]);
  const shape = await readFile(join(r.shapes, `td-${D}-statements-for-account-1.txt`), "utf8");
  assert.match(shape, /no statement row matched the selected account/);
  assert.doesNotMatch(shape, /CANARY|8901|4321/);
});

test("td: monthly stops on an unfamiliar documents page", async () => {
  const files = td(true);
  files["easyweb.td.com/card.html"] = files["easyweb.td.com/empty.html"];
  files["easyweb.td.com/documents.html"] = '<h1>Documents</h1><a href="/preferences">Statement preferences</a>';
  const r = await run(SITES.td, files, { monthly: true, stepMs: 1500 });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "list statement accounts"]);
  assert.equal(r.result.complete, undefined);
});

test("td: monthly checks the whole documents control before clicking its label", async () => {
  const files = td(true);
  files["easyweb.td.com/card.html"] = files["easyweb.td.com/empty.html"];
  files[HOME] = String(files[HOME]).replace('href="/documents.html"', 'href="/documents.html" aria-label="Pay bills"');
  const r = await run(SITES.td, files, { monthly: true });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "money-word", "list statement accounts"]);
  assert.deepEqual(await ls(r.inbox), [`td-all-accounts-${D}.qfx`]);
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
  // This page has no Download button we know: a named gap, nothing clicked.
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "download activity 2"], JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`td-all-accounts-${D}.qfx`]);
  assert.match(said.join(""), /card rows since the last statement: not fetched/);
  assert.doesNotMatch(said.join(""), /moves money/);
});

// The card page's own Download loads TD's transfer servlet in the same tab. The
// owner said yes to opening that one address from that one button. What TD shows
// there has not been seen: these pages are our own guesses.
const SERVLET = "easyweb.td.com/waw/ezw/servlet/OCATransferInServlet.html";

/** Three accounts: a bank one, the card with its servlet Download, a second card. */
function cardWithServlet(servlet: string) {
  const files = td(true);
  const home = "easyweb.td.com/index.html";
  const second = `<tduf-balance-summary-account-row-content><div role="row"><div role="cell"><a href="/card.html">CANARY-ACCOUNT</a><span>0000 00** **** 7777</span></div><div role="cell">-$1.00</div><div role="cell"></div></div></tduf-balance-summary-account-row-content>`;
  const before = String(files[home]).replace('href="/empty.html"', 'href="/da.html"').replace('href="/card.html"', 'href="/waw/webui/acct/card.html"');
  files[home] = before.replace(/(waw\/webui\/acct\/card\.html[\s\S]*?<\/tduf-balance-summary-account-row-content>)/, (row) => row + second);
  assert.notEqual(files[home], before);
  files["easyweb.td.com/waw/webui/acct/card.html"] =
    `<!doctype html><html><body><a href="/index.html">My Accounts</a><ezw-cc-print-download><button type="button" aria-label="Download" onclick="location.href='/waw/ezw/servlet/OCATransferInServlet'">v</button></ezw-cc-print-download></body></html>`;
  files[SERVLET] = `<!doctype html><html><body>${servlet}</body></html>`;
  return files;
}

async function cardRun(t: import("node:test").TestContext, servlet: string) {
  const asked: string[] = [];
  const said: string[] = [];
  const write = process.stderr.write.bind(process.stderr);
  t.mock.method(process.stderr, "write", (m: string) => (said.push(String(m)), write(m)));
  const watched = { ...SITES.td, async run(s: import("../../../src/site.ts").Session) {
    s.page.on("request", (r) => asked.push(new URL(r.url()).pathname));
    await SITES.td.run(s);
  } };
  const r = await run(watched, cardWithServlet(servlet), { stepMs: 8000 });
  return { ...r, asked, said: said.join("") };
}

const ALL = [`td-activity-1-${D}.qfx`, `td-activity-2-${D}.qfx`, `td-activity-3-${D}.qfx`, `td-all-accounts-${D}.qfx`];

test("td card: a file that starts from the servlet is saved", async (t) => {
  const r = await cardRun(t, `<script>location.href = "/act.qfx"</script>`);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), ALL);
});

test("td card: the period and format dialog on the servlet page is used", async (t) => {
  const r = await cardRun(t, `<div role="dialog">
    <div role="combobox" aria-label="Select Period" tabindex="0" onclick="document.getElementById('po').hidden=false">Select</div>
    <div id="po" hidden><div role="option" onclick="window.p=1;this.parentElement.hidden=true">to today (Since last statement)</div></div>
    <div role="combobox" aria-label="Select Download Format" tabindex="0" onclick="document.getElementById('o').hidden=false">Select</div>
    <div id="o" hidden><div role="option" onclick="window.q=1;this.parentElement.hidden=true">Quicken</div></div>
    <button type="button" onclick="if (window.q && window.p) location.href='/act.qfx'">Download</button>
    <button type="button">Close</button></div>`);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), ALL);
});

for (const [name, sign] of [
  ["an amount field", `<label>Amount<input></label>`],
  ["a from account", `<label>From account<select><option>x</option></select></label>`],
  ["a money submit button", `<form><button>Transfer now</button></form>`],
  ["nothing the script knows", `<h1>Welcome</h1>`],
] as const) {
  test(`td card: ${name} on the servlet page gets no click and a named gap`, async (t) => {
    // A tempting dialog beside a transfer sign: the sign outranks it.
    const tempting = name === "nothing the script knows" ? "" :
      `<div role="dialog"><div role="combobox" aria-label="Select Period" tabindex="0">Select</div><button type="button">Download</button></div>`;
    const r = await cardRun(t, `${sign}${tempting}<script>addEventListener("click", () => fetch("/clicked"), true)</script>`);
    assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "download activity 2"], JSON.stringify(r.result));
    assert.ok(r.asked.includes("/waw/ezw/servlet/OCATransferInServlet"), "the page was opened");
    assert.ok(!r.asked.includes("/clicked"), "clicked on an unknown page");
    assert.deepEqual(await ls(r.inbox), ALL.filter((f) => !f.includes("activity-2")));
    assert.match(r.said, /card rows since the last statement: not fetched/);
    assert.match(await readFile(join(r.shapes, `td-${D}-download-activity-2.txt`), "utf8"), /step: download activity 2/);
  });
}

/** The card page itself replaced: `page` is its whole body. */
async function cardPage(t: import("node:test").TestContext, page: string, servlet = "<h1>Welcome</h1>") {
  const said: string[] = [];
  const write = process.stderr.write.bind(process.stderr);
  t.mock.method(process.stderr, "write", (m: string) => (said.push(String(m)), write(m)));
  const files = cardWithServlet(servlet);
  files["easyweb.td.com/waw/webui/acct/card.html"] = `<!doctype html><html><body><a href="/index.html">My Accounts</a>${page}</body></html>`;
  const r = await run(SITES.td, files, { stepMs: 8000 });
  return { ...r, said: said.join("") };
}

const SERVLET_PATH = "/waw/ezw/servlet/OCATransferInServlet";
const PERIOD_DIALOG = `<div role="combobox" aria-label="Select Period" tabindex="0" onclick="document.getElementById('po').hidden=false">Select</div>
  <div id="po" hidden><div role="option" onclick="window.p=1;this.parentElement.hidden=true">to today (Since last statement)</div></div>
  <div role="combobox" aria-label="Select Download Format" tabindex="0" onclick="document.getElementById('o').hidden=false">Select</div>
  <div id="o" hidden><div role="option" onclick="window.q=1;this.parentElement.hidden=true">Quicken</div></div>`;

test("td card: a load the card page starts by itself is blocked, not passed", async (t) => {
  const r = await cardPage(t, `<ezw-cc-print-download></ezw-cc-print-download><script>setTimeout(() => { location.href = "${SERVLET_PATH}"; }, 700);
    setTimeout(() => { document.querySelector("ezw-cc-print-download").innerHTML = '<button type="button" aria-label="Download">v</button>'; }, 1500)</script>`);
  assert.match(r.said, /blocked a page that moves money/);
});

/** The card page whose Download opens the period and format dialog, as on the live site. */
function cardWithDialog(extra: string, servlet: string | Buffer, onPeriod = "") {
  const files = cardWithServlet("");
  files[SERVLET] = servlet;
  files["easyweb.td.com/waw/webui/acct/card.html"] = `<!doctype html><html><body><a href="/index.html">My Accounts</a>
    <ezw-cc-print-download><button type="button" aria-label="Download" onclick="document.getElementById('d').hidden=false">v</button></ezw-cc-print-download>
    <div role="dialog" id="d" hidden>${PERIOD_DIALOG.replace("window.p=1;", `window.p=1;${onPeriod}`)}${extra}
    <button type="button" onclick="fetch('/clicked'); location.href='${SERVLET_PATH}'">Download</button><button type="button">Close</button></div></body></html>`;
  return files;
}

for (const [name, extra, onPeriod, loads] of [
  ["the dialog's own Download loads the servlet once and gives the file", "", "", 1],
  ["a payment field that shows in the dialog stops before its Download", `<label id="am" hidden>Amount<input></label>`, "document.getElementById('am').hidden=false;", 0],
  ["a servlet load before the dialog's Download is blocked", "", `location.href='${SERVLET_PATH}';`, 1],
] as const) {
  test(`td card: ${name}`, async () => {
    const asked: string[] = [];
    const site = { ...SITES.td, async run(s: import("../../../src/site.ts").Session) {
      s.page.on("request", (r) => asked.push(new URL(r.url()).pathname));
      await SITES.td.run(s);
    } };
    const r = await run(site, cardWithDialog(extra, `<!doctype html><html><body><script>fetch("/servlet-loaded"); location.href = "/act.qfx"</script></body></html>`, onPeriod), { stepMs: 8000 });
    assert.equal(asked.filter((a) => a === "/servlet-loaded").length, loads, "servlet pages loaded");
    assert.equal(asked.includes("/clicked"), loads === 1, "the dialog's Download");
    assert.deepEqual(await ls(r.inbox), loads ? ALL : ALL.filter((f) => !f.includes("activity-2")));
  });
}

test("td card: the one servlet pass of a run is not armed again for a second card", async (t) => {
  const files = cardWithServlet(`<a href="/act.qfx" download>file</a><script>location.href = "/act.qfx"</script>`);
  // Both cards use the page whose Download loads the servlet.
  files[HOME] = String(files[HOME]).replace('href="/card.html">CANARY-ACCOUNT</a><span>0000 00** **** 7777', 'href="/waw/webui/acct/card.html">CANARY-ACCOUNT</a><span>0000 00** **** 7777');
  const asked: string[] = [];
  const site = { ...SITES.td, async run(s: import("../../../src/site.ts").Session) {
    s.page.on("request", (r) => asked.push(new URL(r.url()).pathname));
    await SITES.td.run(s);
  } };
  const r = await run(site, files, { stepMs: 8000 });
  assert.equal(asked.filter((a) => a === SERVLET_PATH).length, 1, "one servlet load in a run");
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "download activity 3"], JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), ALL.filter((f) => !f.includes("activity-3")));
});

for (const [name, fields] of [
  ["From date and To date", `<label>From date<input></label><label>To date<input></label>`],
  ["a From and To pair of date inputs", `<label>From<input type="date"></label><label>To<input type="date"></label>`],
  ["From and To with a date placeholder", `<label>From<input placeholder="MM/DD/YYYY"></label><label>To<input placeholder="MM/DD/YYYY"></label>`],
] as const) {
  test(`td card: ${name} beside the known dialog is a download choice, not a transfer form`, async (t) => {
    const r = await cardRun(t, `<div role="dialog">${fields}${PERIOD_DIALOG}
      <button type="button" onclick="if (window.q && window.p) location.href='/act.qfx'">Download</button>
      <button type="button">Close</button></div>`);
    assert.equal(r.result.status, "ok", JSON.stringify(r.result));
    assert.deepEqual(await ls(r.inbox), ALL);
  });
}

test("td card: a To field that takes no date is still a transfer sign", async (t) => {
  const r = await cardRun(t, `<div role="dialog"><label>To<input></label>${PERIOD_DIALOG}<button type="button">Download</button></div>`);
  assert.deepEqual([r.result.status, r.result.step], ["stopped", "download activity 2"], JSON.stringify(r.result));
});

test("td card: the gap's outline waits for the page and includes its frames", async (t) => {
  const r = await cardRun(t, `<iframe srcdoc="<button>Inner</button>"></iframe>
    <script>setTimeout(() => document.body.insertAdjacentHTML("beforeend", '<a href="#x">Export</a>'), 1200)</script>`);
  const shape = await readFile(join(r.shapes, `td-${D}-download-activity-2.txt`), "utf8");
  assert.match(shape, /a "Export"/);
  assert.match(shape, /frame 1:/);
});

test("td card: a card page shown in a frame of the hand-over page is opened as the page itself", async () => {
  const files = cardWithServlet(`<script>location.href = "/act.qfx"</script>`);
  const home = "easyweb.td.com/index.html";
  files[home] = String(files[home]).replace('href="/waw/webui/acct/card.html"', 'href="/waw/ezw/servlet/TransferInFromNorthStarServlet.html"');
  files["easyweb.td.com/waw/ezw/servlet/TransferInFromNorthStarServlet.html"] =
    `<!doctype html><html><frameset cols="*,0"><frame src="/waw/webui/acct/card.html"><frame src="about:blank"></frameset></html>`;
  const r = await run(SITES.td, files, { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), ALL);
});

test("td card: name the account type prompt without choosing or confirming it", async () => {
  const files = cardWithServlet("");
  const path = "/waw/ezw/servlet/TransferInFromNorthStarServlet.html";
  files[HOME] = String(files[HOME]).replace('href="/waw/webui/acct/card.html"', `href="${path}"`);
  files["easyweb.td.com" + path] = '<frameset><frame src="/prompt.html"></frameset>';
  files["easyweb.td.com/prompt.html"] = `<main><h1>Accounts</h1>
    <select onchange="location.href='/changed.html'"><option>Select an Account Type</option>
      <option>Chequing</option><option>Credit Card</option></select>
    <button onclick="location.href='/changed.html'">Confirm</button></main>`;
  let changed = false;
  const r = await run({ ...SITES.td, async run(s) {
    s.page.on("request", (req) => { if (req.url().endsWith("/changed.html")) changed = true; });
    await SITES.td.run(s);
  } }, files);
  assert.equal(changed, false);
  assert.equal(r.result.step, "account type prompt 2");
  assert.equal(r.result.status, "stopped");
  const rows: { key: string; skipped?: boolean }[] = await balances(r.balances);
  assert.deepEqual(rows.filter((b) => b.skipped).map((b) => b.key), ["4321"]);
  assert.deepEqual(await ls(r.inbox), ALL.filter((file) => !file.includes("activity-2")));
});

test("td: a page that goes empty right after the sign-in is loaded once more", async () => {
  const files = td(true);
  const home = "easyweb.td.com/index.html";
  const full = String(files[home]);
  files["easyweb.td.com/ui/ew/fs.html"] = full;
  // The heading shows, then the app draws nothing.
  files[home] = `<!doctype html><html><body><h1>Accounts overview</h1><script>setTimeout(() => (document.body.innerHTML = "<app-root></app-root>"), 300)</script></body></html>`;
  const r = await run(SITES.td, files, { stepMs: 5000 });
  assert.ok((await ls(r.inbox)).includes(`td-all-accounts-${D}.qfx`), JSON.stringify(r.result));
});

const HOME = "easyweb.td.com/index.html";
const CARD_ROWS = [`td-activity-1-${D}.qfx`, `td-activity-2-${D}.qfx`, `td-all-accounts-${D}.qfx`];

test("td: the all-accounts panel that stays open is closed before the account links", async () => {
  const files = td(true);
  // The panel covers the page until its own Close button is pressed.
  files[HOME] = String(files[HOME])
    .replace('id="dl" hidden>', 'id="dl" hidden style="position:fixed;inset:0;background:#fff;z-index:9"><button type="button" onclick="this.parentElement.hidden=true">Close</button>');
  files["easyweb.td.com/empty.html"] = files["easyweb.td.com/da.html"];
  const r = await run(SITES.td, files);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), CARD_ROWS);
});

test("td: a panel that closes by itself after the file does not stop the accounts", async () => {
  const files = td(true);
  // Close shows when the script looks, never takes a click, then goes with its panel (seen live).
  files[HOME] = String(files[HOME])
    .replace('id="dl" hidden>', 'id="dl" hidden style="position:fixed;inset:0;background:#fff;z-index:9"><button type="button" id="x">Close</button>')
    .replace("location.href='/all.qfx'", "{ location.href='/all.qfx'; document.getElementById('x').disabled = true; setTimeout(() => this.parentElement.hidden = true, 4500) }");
  files["easyweb.td.com/empty.html"] = files["easyweb.td.com/da.html"];
  const r = await run(SITES.td, files);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), CARD_ROWS);
});

test("td: a cover on one account is a named gap; the other accounts continue", async (t) => {
  const said: string[] = [];
  const write = process.stderr.write.bind(process.stderr);
  t.mock.method(process.stderr, "write", (m: string) => (said.push(String(m)), write(m)));
  const files = td(true);
  // Something lies over the first account's link only.
  files[HOME] = String(files[HOME]).replace('<a href="/empty.html">CANARY-ACCOUNT</a>',
    '<span style="position:relative;display:inline-block"><a href="/empty.html">CANARY-ACCOUNT</a><span role="note" aria-label="CANARY-NAME" style="position:absolute;inset:0;background:#fff"></span></span>');
  const r = await run(SITES.td, files);
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "download activity 1"], JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`td-activity-2-${D}.qfx`, `td-all-accounts-${D}.qfx`]);
  assert.match(said.join(""), /covered by span\[role=note\] "aaaaaa-aaaa"/);
  assert.ok(!said.join("").includes("CANARY"));
});

test("td: a skipped account is named", async () => {
  const files = td(true);
  const path = "easyweb.td.com/index.html";
  // A third account whose activity page never loads.
  files[path] = String(files[path]).replace(
    "</div></tduf-balance-summary-account-row-content>\n    </tduf-balance-summary>\n      <a href",
    `</div></tduf-balance-summary-account-row-content>
      <tduf-balance-summary-account-row-content><div role="row">
        <div role="cell"><a href="/stall.html">CANARY-ACCOUNT</a><span>0000 00** **** 2222</span></div>
        <div role="cell">-$10.00</div><div role="cell"></div>
      </div></tduf-balance-summary-account-row-content>
    </tduf-balance-summary>
      <a href`,
  );
  files["easyweb.td.com/stall.html"] = "<!doctype html><html><body><p>.</p></body></html>";
  const r = await run(SITES.td, files, { stepMs: 3000 });
  assert.equal(r.result.step, "download activity 3", JSON.stringify(r.result));
  const rows: { key: string; skipped?: boolean }[] = await balances(r.balances);
  assert.deepEqual(rows.filter((b) => b.skipped).map((b) => b.key), ["2222"]);
});
