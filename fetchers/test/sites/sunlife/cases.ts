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

test("sunlife: a page with no total label saves the history and names the plan value as a gap", async () => {
  const r = await run(SITES.sunlife, sunlife());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`sunlife-history-${D}.csv`]);
  assert.equal(r.result.balances, 0);
});

test("sunlife: a statement row with no link is a named gap, the history stays", async () => {
  const r = await run(SITES.sunlife, sunlife({ total: true, rowLink: false }), { monthly: true });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`sunlife-history-${D}.csv`]);
});

test("sunlife: two total labels are not read", async () => {
  const files = sunlife({ total: true });
  const k = "www.sunnet.sunlife.com/client-investment-portfolio.html";
  files[k] = String(files[k]).replace("</body>", "<span>Total balance</span><span>$1.00</span></body>");
  files["www.sunnet.sunlife.com/signin/mysunlife/home.wca.html"] = files[k]!;
  const r = await run(SITES.sunlife, files);
  assert.equal(r.result.balances, 0);
});

test("sunlife: monthly adds the newest statement", async () => {
  const r = await run(SITES.sunlife, sunlife({ total: true }), { monthly: true });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.ok((await ls(r.inbox)).includes(`sunlife-statement-${D}.pdf`));
});
