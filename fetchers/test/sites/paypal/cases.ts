import assert from "node:assert/strict";
import { test } from "node:test";
import { SITES } from "../../../src/sites/index.ts";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { CSV, ls, run, TODAY as D } from "../../helpers.ts";
import { paypal } from "./fixture.ts";

test("paypal: creates a report, waits for it and downloads the new one", async () => {
  const r = await run(SITES.paypal, paypal(), { stepMs: 4000, waitMs: 20_000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`paypal-activity-${D}.csv`]);
  assert.equal(await readFile(join(r.inbox, `paypal-activity-${D}.csv`), "utf8"), String(CSV), "the new report, not an old one");
});

