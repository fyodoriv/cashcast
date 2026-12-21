// A page change in one step skips that step, keeps everything else, and the run
// still says "stopped": a skipped account is never hidden behind a full "ok".
// Also: the masked shape reads child frames (an old page can be only a frameset).

import assert from "node:assert/strict";
import { test } from "node:test";
import { chromium } from "playwright-core";
import { maskedShape } from "../src/shape.ts";
import { cibc } from "../src/sites/cibc.ts";
import { scotiabank } from "../src/sites/scotiabank.ts";
import { balances, ls, run } from "./helpers.ts";
import * as fx from "./site-fixtures.ts";

test("cibc: an account whose download does nothing is skipped and named; the other file is kept", async () => {
  const files = fx.cibc();
  const dl = "www.cibconline.cibc.com/download.html";
  files[dl] = String(files[dl]).replace(
    `location.href = "/export-"`,
    `if (document.getElementById("acct").value === "a2") return; location.href = "/export-"`,
  );
  const r = await run(cibc, files, { stepMs: 2500 });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "download account 2"], JSON.stringify(r.result));
  assert.equal(r.result.files.length, 1);
  assert.deepEqual(await ls(r.inbox), r.result.files.map((f) => f.name));
});

test("scotiabank: balances that cannot be read do not stop the downloads, and are named as a gap", async () => {
  const files = fx.scotiabank();
  const home = "www.scotiaonline.scotiabank.com/index.html";
  files[home] = String(files[home]).replaceAll(/aria-label="(Banking|Credit cards)"/g, 'aria-label="Moved"');
  const r = await run(scotiabank, files, { stepMs: 2500 });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "read balances"], JSON.stringify(r.result));
  assert.equal(r.result.files.length, 2, JSON.stringify(r.result));
  assert.deepEqual(await balances(r.balances), []);
});

test("the masked shape descends into child frames, numbered and never named by address", async () => {
  const browser = await chromium.launch({
    channel: process.env.CASHCAST_FETCH_CHROME ? undefined : "chrome",
    executablePath: process.env.CASHCAST_FETCH_CHROME || undefined,
    headless: true,
  });
  try {
    const page = await browser.newPage();
    await page.setContent(`<iframe srcdoc="<button>Download</button><a href='https://CANARY-HOST.example/x'>Statements</a>"></iframe>`);
    await page.frames()[1].waitForSelector("button");
    const shape = await maskedShape(page, 10_000);
    assert.match(shape, /frame 1:/);
    assert.match(shape, /button/);
    assert.ok(!/CANARY-HOST/.test(shape));
  } finally {
    await browser.close();
  }
});
