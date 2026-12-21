import assert from "node:assert/strict";
import { test } from "node:test";
import { SITES } from "../../../src/sites/index.ts";
import { ls, run, TODAY as D } from "../../helpers.ts";
import { etrade } from "./fixture.ts";

test("etrade: Benefit History and Gains & Losses spreadsheets", async () => {
  const r = await run(SITES.etrade, etrade());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`etrade-benefit-history-${D}.xlsx`, `etrade-gains-losses-${D}.xlsx`]);
  assert.equal(r.result.balances, 0);
});

test("etrade: monthly opens the statements ZIP into its PDFs", async () => {
  const r = await run(SITES.etrade, etrade(), { monthly: true });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual((await ls(r.inbox)).filter((f) => f.endsWith(".pdf")), [
    `etrade-statements-1-${D}.pdf`,
    `etrade-statements-2-${D}.pdf`,
  ]);
});
