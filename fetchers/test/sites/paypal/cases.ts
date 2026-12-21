import assert from "node:assert/strict";
import { test } from "node:test";
import { SITES } from "../../../src/sites/index.ts";
import { ls, run, TODAY as D } from "../../helpers.ts";
import { paypal, paypalReportsPage } from "./fixture.ts";

test("paypal: requests the activity report and waits for it", async () => {
  const r = await run(SITES.paypal, paypal());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`paypal-activity-${D}.csv`]);
});

test("paypal: with no Download on Activity, the report page is opened", async () => {
  const r = await run(SITES.paypal, paypalReportsPage(), { stepMs: 2000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`paypal-activity-${D}.csv`]);
});
