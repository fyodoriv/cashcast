import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";
import { namesMoney } from "../../../src/money-guard.ts";
import { accountOf } from "../../../src/sites/wealthsimple.ts";
import { SITES } from "../../../src/sites/index.ts";
import { balances, ls, run, TODAY as D } from "../../helpers.ts";
import { wealthsimple } from "./fixture.ts";

const site = SITES.wealthsimple;
const OK = { stepMs: 4000, waitMs: 8000 };
const HOME = "https://my.wealthsimple.com/app/home";

test("wealthsimple: signs in by address, reads each investment link, exports every account's CSV", async () => {
  const r = await run(site, wealthsimple(), OK);
  // Named for the account, whatever order the site gives them in (card first here).
  assert.deepEqual(await ls(r.inbox), [`wealthsimple-chequing-activities-${D}.csv`, `wealthsimple-credit-card-activities-${D}.csv`]);
  assert.deepEqual(await balances(r.balances), [
    { key: "TFSA", kind: "investment", amount: 100000 },
    { key: "FHSA", kind: "investment", amount: 200 },
    { key: "Personal", kind: "investment", amount: 500 },
    { key: "5678", kind: "bank", amount: 30000 },
    { key: "9012", kind: "card", amount: 4000, signed: false },
  ]);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
});

test("wealthsimple: chequing and card balances come from each account's own page, never the savings group", async () => {
  const r = await run(site, wealthsimple({ digits: ["1111", "2222"] }), OK);
  const all = await balances(r.balances);
  assert.deepEqual(all.filter((b) => b.kind !== "investment"), [{ key: "1111", kind: "bank", amount: 30000 }, { key: "2222", kind: "card", amount: 4000, signed: false }]);
  assert.equal(all.length, 5, "the savings account is not read");
});

test("wealthsimple: an account page without digits is a named gap and the other files are kept", async () => {
  const files = wealthsimple();
  const page = "my.wealthsimple.com/app/account-details/id-0.html";
  files[page] = String(files[page]).replace(/<button type="button" aria-label="View account details">.*?<\/button>/s, "");
  const r = await run(site, files, { ...OK, stepMs: 2500 });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "read bank and card balances"], JSON.stringify(r.result));
  assert.equal((await ls(r.inbox)).length, 2);
});

test("wealthsimple: a signed-in address is declared (host and path seen live)", () => {
  assert.deepEqual(site.signedInAddress, { host: "my.wealthsimple.com", path: "/app/home" });
  assert.ok(site.moneyPages, "money pages are blocked");
});

test("wealthsimple: Home without a Home heading or the account landmark is signed in by its address", async () => {
  const files = wealthsimple();
  const home = "my.wealthsimple.com/app/home.html";
  files[home] = String(files[home]).replace('<button type="button">Add account</button>', "");
  // The start page signs in on its own, then lands on Home (the passkey was approved).
  files["my.wealthsimple.com/app/login.html"] = `<!doctype html><h1>Welcome</h1><script>setTimeout(() => location.replace("/app/home"), 100)</script>`;
  const r = await run(site, files, OK);
  assert.equal((await ls(r.inbox)).length, 2, JSON.stringify(r.result));
});

test("wealthsimple: fewer files than account boxes keeps the files and names the gap", async () => {
  const r = await run(site, wealthsimple({ dialogAccounts: ["CANARY-ACCOUNT", "B", "C", "D", "E"], files: 3 }), OK);
  assert.equal((await ls(r.inbox)).length, 3, JSON.stringify(r.result));
  assert.equal(r.result.files.length, 3);
  assert.equal(r.result.step, "export activity");
  assert.equal(r.result.complete, true);
  assert.deepEqual(r.result.gaps, ["name activity files"]);
  const shape = await readFile(join(r.shapes, `wealthsimple-${D}-export-activity.txt`), "utf8");
  assert.match(shape, /account boxes: 5, files: 3, unidentified: 1, duplicate names: 0/);
  assert.match(shape, /checkbox/);
  assert.doesNotMatch(shape, /CANARY|5678|9012|XXXX0000/i);
});

test("wealthsimple: a nicknamed non-registered account is never counted as Personal", async () => {
  const groups = [{ label: "TFSA", accounts: [["TFSA", "$3.00"]] as [string, string][] }, { label: "Non-registered", accounts: [["Non-registered", "$4.00"], ["Non-registered kid", "$5.00"]] as [string, string][] }];
  const r = await run(site, wealthsimple({ groups }), OK);
  assert.deepEqual(await balances(r.balances), [{ key: "TFSA", kind: "investment", amount: 300 }, { key: "Personal", kind: "investment", amount: 400 }, { key: "5678", kind: "bank", amount: 30000 }, { key: "9012", kind: "card", amount: 4000, signed: false }]);
  assert.equal((await ls(r.inbox)).length, 2, "files are kept");
  // Leaving it out is expected every week, so the bank is done.
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
});

test("wealthsimple: two plain non-registered accounts are not summed into one balance", async () => {
  const groups = [{ label: "TFSA", accounts: [["TFSA", "$3.00"]] as [string, string][] }, { label: "Non-registered", accounts: [["Non-registered", "$4.00"], ["Non-registered", "$5.00"]] as [string, string][] }];
  const r = await run(site, wealthsimple({ groups }), OK);
  assert.deepEqual((await balances(r.balances)).map((b) => b.key), ["TFSA", "5678", "9012"]);
  assert.equal(r.result.step, "read other investment balances", JSON.stringify(r.result));
  assert.equal((await ls(r.inbox)).length, 2, "files are kept");
});

test("wealthsimple: a stand-alone investment account is read by its own name", async () => {
  const groups = [{ label: "", accounts: [["Crypto", "$2.00"]] as [string, string][] }];
  const r = await run(site, wealthsimple({ groups }), OK);
  assert.deepEqual((await balances(r.balances)).filter((b) => b.kind === "investment"), [{ key: "Crypto", kind: "investment", amount: 200 }]);
});

test("wealthsimple: monthly saves the newest month's CSV for each account, month read from the group header", async () => {
  const r = await run(site, wealthsimple(), { ...OK, monthly: true });
  assert.deepEqual((await ls(r.inbox)).filter((n) => n.includes("statement")), [1, 2].map((i) => `wealthsimple-statement-${i}-${D}.csv`));
});

test("wealthsimple: monthly finds the month inside each row too", async () => {
  const r = await run(site, wealthsimple({ monthInRow: true }), { ...OK, monthly: true });
  assert.equal((await ls(r.inbox)).filter((n) => n.includes("statement")).length, 2, JSON.stringify(r.result));
});

test("wealthsimple: a statement list with no readable month saves none and keeps the activity files", async () => {
  const r = await run(site, wealthsimple({ statements: [{ header: "Latest", rows: ["A", "B"] }] }), { ...OK, monthly: true });
  const names = await ls(r.inbox);
  assert.equal(names.filter((n) => n.includes("statement")).length, 0, JSON.stringify(r.result));
  assert.equal(names.filter((n) => n.includes("activities")).length, 2);
});

test("wealthsimple: no money page is opened and no money control is clicked", async () => {
  const r = await run(site, wealthsimple(), { ...OK, monthly: true });
  assert.ok(!(await ls(r.inbox)).some((n) => n.includes("money-page")), "the money page's own download never arrived");
  for (const path of ["/app/transfer", "/app/transfers/new", "/app/trade/buy", "/app/orders", "/app/funding", "/app/send-money", "/app/pay-bills"]) {
    assert.ok(site.moneyPages!.test(`https://my.wealthsimple.com${path}`), path);
  }
  for (const path of ["/app/home", "/app/activity", "/app/docs", "/app/account-details/abc"]) {
    assert.ok(!site.moneyPages!.test(`https://my.wealthsimple.com${path}`), path);
  }
  // Control names seen on the live site, 2026-12-22.
  for (const text of ["Transfer money", "Interac e-Transfer", "Send wire transfer", "Send international transfer"]) {
    assert.ok(namesMoney({ text, label: "", href: "" }, site.moneyPages!, HOME), text);
  }
});

const NAMES = (D: string) => [`wealthsimple-chequing-activities-${D}.csv`, `wealthsimple-credit-card-activities-${D}.csv`];

test("wealthsimple: each file is named for its account whatever order the site gives them in", async () => {
  for (const exports of [["card", "chequing"], ["chequing", "card"]] as const) {
    const r = await run(site, wealthsimple({ exports: [...exports] }), OK);
    assert.deepEqual(await ls(r.inbox), NAMES(D), exports.join());
    assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  }
});

test("wealthsimple: a file whose account cannot be told is saved under a plain name and named as a gap", async () => {
  const r = await run(site, wealthsimple({ dialogAccounts: ["Chequing", "Credit card", "Savings"], exports: ["chequing", "other", "card"] }), OK);
  assert.deepEqual(await ls(r.inbox), [`wealthsimple-activity-2-${D}.csv`, ...NAMES(D)].sort());
  assert.equal(r.result.step, "name activity files", JSON.stringify(r.result));
});

test("wealthsimple: two files for one account keep both, the second under a plain name, with the gap", async () => {
  const r = await run(site, wealthsimple({ exports: ["chequing", "chequing"] }), OK);
  assert.deepEqual(await ls(r.inbox), [`wealthsimple-activity-2-${D}.csv`, NAMES(D)[0]].sort());
  assert.equal(r.result.step, "name activity files", JSON.stringify(r.result));
  const shape = await readFile(join(r.shapes, `wealthsimple-${D}-name-activity-files.txt`), "utf8");
  assert.match(shape, /account boxes: 2, files: 2, unidentified: 0, duplicate names: 1/);
});

test("wealthsimple: no digits read for the chequing page means its file is not guessed", async () => {
  const files = wealthsimple();
  const page = "my.wealthsimple.com/app/account-details/id-0.html";
  files[page] = String(files[page]).replace(/<button type="button" aria-label="View account details">.*?<\/button>/s, "");
  const r = await run(site, files, { ...OK, stepMs: 2500 });
  assert.ok(!(await ls(r.inbox)).some((n) => n.includes("chequing")), JSON.stringify(r.result));
});

test("wealthsimple: labelled total beside View card details excludes pending charges and rewards", async () => {
  const files = wealthsimple();
  const key = "my.wealthsimple.com/app/account-details/id-1.html";
  files[key] = String(files[key]).replace("Manage card", "View card details")
    .replace('<p>Total balance</p><h2>$40.00</h2>', '<h2>Total balance</h2><span>$40.00</span><p>Pending</p><h2>$9.00</h2>');
  const r = await run(site, files, OK);
  assert.deepEqual((await balances(r.balances)).filter(b => b.kind === "card"),
    [{ key: "9012", kind: "card", amount: 4000, signed: false }]);
  assert.equal((await ls(r.inbox)).length, 2);
});

test("wealthsimple: a missing card total never falls back to a reward heading", async () => {
  const files = wealthsimple();
  const key = "my.wealthsimple.com/app/account-details/id-1.html";
  files[key] = String(files[key]).replace('<h2>$40.00</h2><h2>Cash back</h2>', '<span>Unavailable</span><h2>Cash back</h2><h2>$9.00</h2>');
  const r = await run(site, files, { ...OK, stepMs: 2500 });
  assert.deepEqual((await balances(r.balances)).filter(b => b.kind === "card"), []);
  assert.equal((await ls(r.inbox)).length, 2);
});

test("wealthsimple: missing first balance preserves both file names and the other balance", async () => {
  const files = wealthsimple();
  const key = "my.wealthsimple.com/app/account-details/id-0.html";
  files[key] = String(files[key]).replace('<h1>$300.00</h1>', '<h1>Unavailable</h1>');
  const r = await run(site, files, { ...OK, stepMs: 2500 });
  assert.deepEqual(await ls(r.inbox), [`wealthsimple-chequing-activities-${D}.csv`, `wealthsimple-credit-card-activities-${D}.csv`]);
  assert.deepEqual((await balances(r.balances)).filter(b => b.kind !== "investment"),
    [{ key: "9012", kind: "card", amount: 4000, signed: false }]);
});

test("wealthsimple: conflicting tails in the card control cannot identify a balance", async () => {
  const files = wealthsimple();
  const key = "my.wealthsimple.com/app/account-details/id-1.html";
  files[key] = String(files[key]).replace('type="button"><p>Manage card', 'type="button" aria-label="Manage card 2222"><p>Manage card');
  const r = await run(site, files, OK);
  assert.deepEqual((await balances(r.balances)).filter(b => b.kind === "card"), []);
});

test("wealthsimple: a shared tail does not identify an export", () => {
  assert.equal(accountOf(Buffer.from("account_number\nXXXX1111\n"), { bank: "1111", card: "1111" }), undefined);
});

test("wealthsimple: delayed chequing digits identify the balance and export", async () => {
  const files = wealthsimple();
  const page = "my.wealthsimple.com/app/account-details/id-0.html";
  files[page] = String(files[page])
    .replace('<span>•••• 5678</span>', '<span id="mask">••••</span><span role="status"></span>')
    .replace("</body>", '<script>setTimeout(() => document.querySelector("#mask").textContent = "•••• 5678", 900)</script></body>');
  const r = await run(site, files, OK);
  assert.deepEqual((await balances(r.balances)).filter(b => b.kind !== "investment"), [
    { key: "5678", kind: "bank", amount: 30000 },
    { key: "9012", kind: "card", amount: 4000, signed: false },
  ]);
  assert.deepEqual(await ls(r.inbox), NAMES(D));
  assert.equal(r.result.status, "ok");
});
