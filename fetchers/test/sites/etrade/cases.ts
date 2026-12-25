import assert from "node:assert/strict";
import { test } from "node:test";
import { SITES } from "../../../src/sites/index.ts";
import { balances, ls, run, TODAY as D } from "../../helpers.ts";
import { etrade } from "./fixture.ts";
import type { Site } from "../../../src/site.ts";

test("etrade: Benefit History and one Gains & Losses file per tax year, and the plan's current value", async () => {
  const r = await run(SITES.etrade, etrade(), { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [
    `etrade-benefit-history-${D}.xlsx`,
    `etrade-gains-losses-2024-${D}.xlsx`,
    `etrade-gains-losses-2025-${D}.xlsx`,
    `etrade-gains-losses-2026-${D}.xlsx`,
  ]);
  // The "Current account value" tile, not the "Total" tile that adds unvested grants.
  assert.deepEqual(await balances(r.balances), [{ key: "ETRADE", kind: "investment", amount: 123456 }]);
});

test("etrade: a year the page does not list is not asked for", async () => {
  const r = await run(SITES.etrade, etrade({ years: ["2026"] }), { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual((await ls(r.inbox)).filter((f) => f.includes("gains-losses")), [`etrade-gains-losses-2026-${D}.xlsx`]);
});

test("etrade: monthly opens the statements ZIP into its PDFs", async () => {
  const r = await run(SITES.etrade, etrade(), { monthly: true, stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual((await ls(r.inbox)).filter((f) => f.endsWith(".pdf")), [
    `etrade-statements-1-${D}.pdf`,
    `etrade-statements-2-${D}.pdf`,
  ]);
});

test("etrade: a statements step that drifts is a named gap and the saved files stay", async () => {
  const files = etrade();
  files["us.etrade.com/etx/pxy/accountdocs.html"] = "<!doctype html><h1>Documents</h1>";
  const r = await run(SITES.etrade, files, { monthly: true, stepMs: 3000 });
  assert.equal(r.result.step, "statements", JSON.stringify(r.result));
  assert.equal((await ls(r.inbox)).filter((f) => f.endsWith(".xlsx")).length, 4);
});

test("etrade: a year with no sales shows the page's empty message: no file, no gap, the other years still saved", async () => {
  const r = await run(SITES.etrade, etrade({ emptyYears: ["2025"] }), { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual((await ls(r.inbox)).filter((f) => f.includes("gains-losses")), [
    `etrade-gains-losses-2024-${D}.xlsx`,
    `etrade-gains-losses-2026-${D}.xlsx`,
  ]);
});

test("etrade: the year picked first still gets its file when its option shows a check mark", async () => {
  const r = await run(SITES.etrade, etrade({ years: ["2026", "2025"] }), { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual((await ls(r.inbox)).filter((f) => f.includes("gains-losses")), [
    `etrade-gains-losses-2025-${D}.xlsx`,
    `etrade-gains-losses-2026-${D}.xlsx`,
  ]);
});

test("etrade: a year whose Download button is shown but off has nothing: no gap; the other years are saved", async () => {
  const r = await run(SITES.etrade, etrade({ silentYears: ["2025", "2024"] }), { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual((await ls(r.inbox)).filter((f) => f.includes("gains-losses")), [`etrade-gains-losses-2026-${D}.xlsx`]);
});

test("etrade: a year with no Download button at all is a named gap; the other years are saved", async () => {
  const r = await run(SITES.etrade, etrade({ missingYears: ["2025", "2024"] }), { stepMs: 8000 });
  assert.equal(r.result.status, "stopped", JSON.stringify(r.result));
  assert.equal(r.result.complete, true, JSON.stringify(r.result));
  assert.equal(r.result.step, "gains and losses 2", JSON.stringify(r.result));
  assert.deepEqual(r.result.gaps, ["gains and losses 3"], JSON.stringify(r.result));
  assert.deepEqual((await ls(r.inbox)).filter((f) => f.includes("gains-losses")), [`etrade-gains-losses-2026-${D}.xlsx`]);
});

test("etrade: a year that shows the page's own empty message is not a gap", async () => {
  const r = await run(SITES.etrade, etrade({ emptyYears: ["2025", "2024"] }), { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
});

const allSilent: [string, { silentYears?: string[]; missingYears?: string[] }][] = [
  ["every button is off", { silentYears: ["2026", "2025", "2024"] }],
  ["no year has a button", { missingYears: ["2026", "2025", "2024"] }],
];
for (const [name, opts] of allSilent) {
  test(`etrade: when no year gives a file and none says it is empty (${name}), the run fails with its cause`, async () => {
    const r = await run(SITES.etrade, etrade(opts), { stepMs: 8000 });
    assert.equal(r.result.status, "stopped", JSON.stringify(r.result));
    assert.equal(r.result.reason, "drift", JSON.stringify(r.result));
    assert.equal(r.result.step, "gains and losses", JSON.stringify(r.result));
    assert.notEqual(r.result.complete, true, JSON.stringify(r.result));
    assert.deepEqual((await ls(r.inbox)).filter((f) => f.includes("gains-losses")), []);
  });
}

test("etrade: a Download button that turns on late still gives its file", async () => {
  const r = await run(SITES.etrade, etrade({ lateYears: ["2025"] }), { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal((await ls(r.inbox)).filter((f) => f.includes("gains-losses")).length, 3);
});

test("etrade: a year with the page's empty notice in unknown words is not a gap; with a table on the page it is", async () => {
  const r = await run(SITES.etrade, etrade({ noticeYears: ["2025", "2024"] }), { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  const n = await run(SITES.etrade, etrade({ noticeYears: ["2024"], noticeText: "We were not able to find any gains or losses. Adjust the filters and try again" }), { stepMs: 8000 });
  assert.equal(n.result.status, "ok", JSON.stringify(n.result));
  const t = await run(SITES.etrade, etrade({ noticeYears: ["2024"], noticeTable: true }), { stepMs: 8000 });
  assert.equal(t.result.step, "gains and losses 3", JSON.stringify(t.result));
});

for (const noticeText of ["Something went wrong", "We couldn\u2019t show your results", "This page didn't load", "We could not find any gains. Something went wrong",
    "We could not find any gains or losses. There was a problem loading your data", "We could not find any gains or losses because of a temporary issue. Please try again later"]) {
  test(`etrade: a notice with the words of a failure is a named gap (${noticeText})`, async () => {
    const w = await run(SITES.etrade, etrade({ noticeYears: ["2024"], noticeText }), { stepMs: 8000 });
    assert.equal(w.result.step, "gains and losses 3", JSON.stringify(w.result));
  });
}

test("etrade: a year whose empty message comes late is not a gap", async () => {
  const r = await run(SITES.etrade, etrade({ lateEmptyYears: ["2025"] }), { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual((await ls(r.inbox)).filter((f) => f.includes("gains-losses")), [
    `etrade-gains-losses-2024-${D}.xlsx`,
    `etrade-gains-losses-2026-${D}.xlsx`,
  ]);
});

test("etrade: a slow year is read from its own reload, not from the year before", async () => {
  const slow: Site = {
    ...SITES.etrade,
    async run(s) {
      await s.page.route("**/slow-year", async (route) => {
        await new Promise((done) => setTimeout(done, 2500));
        await route.fulfill({ body: "ok" });
      });
      await SITES.etrade.run(s);
    },
  };
  const r = await run(slow, etrade({ slowYears: ["2025"] }), { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal((await ls(r.inbox)).filter((f) => f.includes("gains-losses")).length, 2);
});

test("etrade: a late request never turns the old year's empty message into this year's", async () => {
  const r = await run(SITES.etrade, etrade({ emptyYears: ["2026"], lateRequestYears: ["2025"] }), { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual((await ls(r.inbox)).filter((f) => f.includes("gains-losses")), [
    `etrade-gains-losses-2024-${D}.xlsx`,
    `etrade-gains-losses-2025-${D}.xlsx`,
  ]);
});

test("etrade: a message that never changes is a gap, not an empty year", async () => {
  const r = await run(SITES.etrade, etrade({ emptyYears: ["2026", "2025"], stickyEmpty: true }), { stepMs: 6000 });
  assert.equal(r.result.status, "stopped", JSON.stringify(r.result));
  assert.equal(r.result.complete, true, JSON.stringify(r.result));
  assert.deepEqual(r.result.gaps ?? [], [], JSON.stringify(r.result));
  assert.equal(r.result.step, "gains and losses 2", JSON.stringify(r.result));
  assert.deepEqual((await ls(r.inbox)).filter((f) => f.includes("gains-losses")), [`etrade-gains-losses-2024-${D}.xlsx`]);
});

test("etrade: a message that names the picked year is that year's", async () => {
  const r = await run(SITES.etrade, etrade({ emptyYears: ["2026", "2025"], stickyEmpty: true, namedYear: true }), { stepMs: 6000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
});
