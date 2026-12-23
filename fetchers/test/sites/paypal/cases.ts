import assert from "node:assert/strict";
import { test } from "node:test";
import { SITES } from "../../../src/sites/index.ts";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { CSV, ls, run, TODAY as D } from "../../helpers.ts";
import { paypal } from "./fixture.ts";

test("paypal: asks for six months and downloads the report it made", async () => {
  const r = await run(SITES.paypal, paypal(), { stepMs: 4000, waitMs: 20_000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`paypal-activity-${D}.csv`]);
  assert.equal(await readFile(join(r.inbox, `paypal-activity-${D}.csv`), "utf8"), String(CSV), "the new report, not an old one");
});


test("paypal: a date range that cannot be set stops at a named step and saves nothing", async () => {
  const r = await run(SITES.paypal, paypal(["Since last download"]), { stepMs: 2500, waitMs: 8000 });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "set date range"], JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), []);
});

test("paypal: a signed-in address waits for the page before the first step", async () => {
  const files = paypal();
  // Signed in by address first; the page (and its session) is ready only later.
  files["www.paypal.com/signin.html"] = "<!doctype html><html><body><script>history.replaceState(null, '', '/myaccount/summary'); setTimeout(() => { sessionStorage.ready = 1; document.body.innerHTML = '<main><h2>Money</h2></main>'; }, 3500)</script></body></html>";
  const report = "www.paypal.com/reports/dlog.html";
  files[report] = String(files[report]).replace("<body>", `<body><script>if (!sessionStorage.ready) document.write("<template>")</script>`);
  const r = await run(SITES.paypal, files, { stepMs: 6000, waitMs: 20_000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
});

test("paypal: with no second report for the same day, today's own six-month report is used", async () => {
  const r = await run(SITES.paypal, paypal(undefined, true), { stepMs: 4000, waitMs: 20_000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`paypal-activity-${D}.csv`]);
});

test("paypal: today's report of an older period is never taken for the last six months", async () => {
  const r = await run(SITES.paypal, paypal(undefined, true, "Jan 1, 2026 - Jun 30, 2026"), { stepMs: 4000, waitMs: 12_000 });
  assert.equal(r.result.reason, "drift", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), []);
});

test("paypal: a range pick the form loses is made again after one reload", async () => {
  const r = await run(SITES.paypal, paypal(undefined, false, undefined, true), { stepMs: 4000, waitMs: 20_000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
});

test("paypal: today's report is found below an older one, and may end some days back", async () => {
  const r = await run(SITES.paypal, paypal(undefined, true, "Jun 6, 2026 - Dec 3, 2026", false, "Nov 1, 2026 - Nov 30, 2026"), { stepMs: 4000, waitMs: 12_000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
});

test("paypal: a six-month report of whole months, ended at the last month's end, is ours", async () => {
  // Seen 2026-12-23: "Past 6 months" covered 1 June to 30 November, 23 days back.
  const files = paypal(undefined, true, "Jun 1, 2026 - Nov 30, 2026");
  const report = "www.paypal.com/reports/dlog.html";
  files[report] = String(files[report]).replaceAll("<td>Dec 6, 2026</td>", "<td>Dec 23, 2026</td>");
  const r = await run(SITES.paypal, files, { stepMs: 4000, waitMs: 12_000, today: "2026-12-23" });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), ["paypal-activity-2026-12-23.csv"]);
});

test("paypal: a report that ended before the last month's end is never ours", async () => {
  const files = paypal(undefined, true, "May 1, 2026 - Oct 31, 2026");
  const report = "www.paypal.com/reports/dlog.html";
  files[report] = String(files[report]).replaceAll("<td>Dec 6, 2026</td>", "<td>Dec 23, 2026</td>");
  const r = await run(SITES.paypal, files, { stepMs: 4000, waitMs: 12_000, today: "2026-12-23" });
  assert.equal(r.result.reason, "drift", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), []);
});

for (const range of ["Sep 1, 2026 - Nov 30, 2026", "Dec 6, 2025 - Dec 6, 2026"]) {
  test(`paypal: a report the owner made today for another length is never taken (${range})`, async () => {
    const r = await run(SITES.paypal, paypal(undefined, true, range), { stepMs: 4000, waitMs: 12_000 });
    assert.equal(r.result.reason, "drift", JSON.stringify(r.result));
    assert.deepEqual(await ls(r.inbox), []);
  });
}
