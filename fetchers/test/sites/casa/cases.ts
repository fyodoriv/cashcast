import assert from "node:assert/strict";
import { test } from "node:test";
import { SITES } from "../../../src/sites/index.ts";
import { balances, ls, run, TODAY as D } from "../../helpers.ts";
import { casa } from "./fixture.ts";

test("casa: the vault's BTC and the accounting CSV", async () => {
  const r = await run(SITES.casa, casa());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`casa-transactions-${D}.csv`]);
  assert.deepEqual(await balances(r.balances), [{ key: "BTC", kind: "crypto", amount: 12345678 }]);
});
