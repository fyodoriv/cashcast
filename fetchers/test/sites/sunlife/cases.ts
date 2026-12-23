import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";
import { SITES } from "../../../src/sites/index.ts";
import { balances, ls, run, TODAY as D } from "../../helpers.ts";
import { sunlife } from "./fixture.ts";

test("sunlife: member route bypasses the generic error at the host root", () => {
  assert.equal(new URL(SITES.sunlife.start).pathname, "/signin/mysunlife/home.wca");
});

test("sunlife: plan value and the history CSV built in the page", async () => {
  const r = await run(SITES.sunlife, sunlife({ total: true }));
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`sunlife-history-${D}.csv`]);
  assert.deepEqual(await balances(r.balances), [{ key: "RRSP", kind: "investment", amount: 1234567 }]);
  const csv = await readFile(join(r.inbox, `sunlife-history-${D}.csv`), "utf8");
  assert.match(csv, /^Date,Plan,Transaction type,Fund name,Units,Unit price,Amount\n2026-11-02,/);
});

test("sunlife: a statement row with no link is a named gap, the history stays", async () => {
  const r = await run(SITES.sunlife, sunlife({ total: true, rowLink: false }), { monthly: true });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "statement"], JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`sunlife-history-${D}.csv`]);
});

test("sunlife: a third amount in the plan block is not read", async () => {
  const files = sunlife({ total: true });
  const k = "www.sunnet.sunlife.com/client-investment-portfolio.html";
  files[k] = String(files[k]).replace("</body>", "<span>$1.00</span></body>");
  files["www.sunnet.sunlife.com/signin/mysunlife/home.wca.html"] = files[k]!;
  const r = await run(SITES.sunlife, files);
  assert.equal(r.result.balances, 0);
  assert.equal(r.result.step, "read plan value");
});

test("sunlife: monthly adds the newest statement", async () => {
  const r = await run(SITES.sunlife, sunlife({ total: true }), { monthly: true });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.ok((await ls(r.inbox)).includes(`sunlife-statement-${D}.pdf`));
});

test("sunlife: a French page gives the same files and balance (names are not needed)", async () => {
  const r = await run(SITES.sunlife, sunlife({ total: true, fr: true }));
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`sunlife-history-${D}.csv`]);
  assert.deepEqual(await balances(r.balances), [{ key: "RRSP", kind: "investment", amount: 1234567 }]);
});

test("sunlife: an unread plan value is a gap in the report, not an ok", async () => {
  const r = await run(SITES.sunlife, sunlife({ total: false }));
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "read plan value"], JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`sunlife-history-${D}.csv`]);
});

test("sunlife: a preferences pop-up over the history page is closed by its own Close, never confirmed", async () => {
  const r = await run(SITES.sunlife, sunlife({ total: true, prefs: true }));
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`sunlife-history-${D}.csv`]);
});

test("sunlife: the bank's own error page before sign-in: the start address is opened again once", async () => {
  const ok = await run(SITES.sunlife, sunlife({ total: true, error: "once" }));
  assert.equal(ok.result.status, "ok", JSON.stringify(ok.result));
  assert.deepEqual(await ls(ok.inbox), [`sunlife-history-${D}.csv`]);
  const stuck = await run(SITES.sunlife, sunlife({ total: true, error: "always" }), { stepMs: 4000, waitMs: 3000 });
  assert.deepEqual([stuck.result.status, stuck.result.step], ["stopped", "bank error page"], JSON.stringify(stuck.result));
});

test("sunlife: a closed preferences panel parked outside the view does not stop the run", async () => {
  const r = await run(SITES.sunlife, sunlife({ total: true, parked: true }));
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`sunlife-history-${D}.csv`]);
});

test("sunlife: an unknown dialog stops the run also when a closed panel is parked outside the view", async () => {
  const r = await run(SITES.sunlife, sunlife({ total: true, parked: true, unknown: true }), { stepMs: 8000 });
  assert.equal(r.result.reason, "unknown-popup", JSON.stringify(r.result));
});

test("sunlife: a history table without its class name is found by its headers", async () => {
  const r = await run(SITES.sunlife, sunlife({ total: true, plainTable: true }));
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  const csv = await readFile(join(r.inbox, `sunlife-history-${D}.csv`), "utf8");
  assert.match(csv, /\n2026-11-02,/);
});

test("sunlife: the page for an idle session opens the start address again", async () => {
  const r = await run(SITES.sunlife, sunlife({ total: true, error: "once", idle: true }));
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
});

test("sunlife: a panel that only flashes while the page loads is not a pop-up; a Close that works late is pressed again", async () => {
  for (const o of [{ flash: true }, { slowClose: true }]) {
    const r = await run(SITES.sunlife, sunlife({ total: true, ...o }), { stepMs: 8000 });
    assert.equal(r.result.status, "ok", JSON.stringify([o, r.result]));
  }
});
