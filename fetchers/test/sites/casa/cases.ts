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

test("casa: keep history when the vault dashboard shows no total", async () => {
  const files = casa();
  const path = "app.keys.casa/index.html";
  files[path] = String(files[path]).replace(/<p .*?<\/p>/, "");
  const r = await run(SITES.casa, files);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`casa-transactions-${D}.csv`]);
  assert.deepEqual(await balances(r.balances), []);
});

test("casa: a malformed total is a stop", async () => {
  const files = casa();
  const path = "app.keys.casa/index.html";
  files[path] = String(files[path]).replace("0.12345678 BTC", "unavailable");
  const r = await run(SITES.casa, files);
  assert.equal(r.result.reason, "drift");
  assert.deepEqual(await ls(r.inbox), []);
});
