// A page change in one step skips that step, keeps everything else, and the run
// still says "stopped": a skipped account is never hidden behind a full "ok".
// Also: the masked shape reads child frames (an old page can be only a frameset).

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";
import { chromium } from "playwright-core";
import { maskedShape } from "../src/shape.ts";
import { cibc } from "../src/sites/cibc.ts";
import { scotiabank } from "../src/sites/scotiabank.ts";
import { td } from "../src/sites/td.ts";
import { balances, html, ls, run } from "./helpers.ts";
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

test("cibc: every skipped step is named and has its own outline", async () => {
  const files = fx.cibc();
  const dl = "www.cibconline.cibc.com/download.html";
  files[dl] = String(files[dl]).replace(`location.href = "/export-"`, `return; location.href = "/export-"`);
  const r = await run(cibc, files, { stepMs: 2500 });
  assert.deepEqual([r.result.step, r.result.gaps], ["download account 1", ["download account 2"]], JSON.stringify(r.result));
  const saved = (await ls(r.shapes)).join(" ");
  for (const n of [1, 2]) assert.match(saved, new RegExp(`-download-account-${n}\\.txt`));
});

test("scotiabank: balances that cannot be read do not stop the downloads, and are named as a gap", async () => {
  const files = fx.scotiabank();
  const home = "www.scotiaonline.scotiabank.com/index.html";
  files[home] = String(files[home]).replaceAll(/aria-label="(Banking|Credit cards)"/g, 'aria-label="Moved"');
  const r = await run(scotiabank, files, { stepMs: 2500 });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "drift", "read balances"], JSON.stringify(r.result));
  assert.equal(r.result.files.length, 2, JSON.stringify(r.result));
  await assert.rejects(balances(r.balances), "no empty balance record");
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

const BANK_ERROR = "<h1>We’re sorry, there’s been an error</h1><button>OK</button>";
const cibcHome = "www.cibconline.cibc.com/index.html";
const signInWait = { headed: true, headless: true, waitMs: 6000, stepMs: 2500 } as const;

test("cibc: the bank's error page is loaded once more, then the run goes on", async () => {
  const files = fx.cibc();
  files[cibcHome] = String(files[cibcHome]).replace("<body>",
    `<body><script>if (!sessionStorage.seen) { sessionStorage.seen = "1"; document.write(${JSON.stringify(BANK_ERROR)} + "<template>"); }</script>`);
  const r = await run(cibc, files, signInWait);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
});

test("cibc: an error page that stays stops with its own step, not as a missed sign-in", async () => {
  const files = fx.cibc();
  files[cibcHome] = html(BANK_ERROR);
  const r = await run(cibc, files, signInWait);
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "error", "bank error page"], JSON.stringify(r.result));
});

test("cibc: the card form that replaces the account form is waited for", async () => {
  const files = fx.cibc();
  const dl = "www.cibconline.cibc.com/download.html";
  // Picking the card swaps the form a moment later. Until then the old one is
  // still on screen and starts nothing.
  files[dl] = String(files[dl]).replace(
    "</body>",
    `<script>document.getElementById("acct").addEventListener("change", (e) => {
      if (e.target.value !== "a2") return;
      const real = document.getElementById("dl");
      const act = real.onclick; real.onclick = null;
      setTimeout(() => { for (const id of ["from", "to"]) document.getElementById(id).value = ""; real.onclick = act; }, 900);
    });</script></body>`,
  );
  const r = await run(cibc, files, { stepMs: 2500 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal(r.result.files.length, 2, JSON.stringify(r.result));
});

test("td: signed in by address before the overview draws, it waits for the accounts", async () => {
  const files = fx.td(true);
  // Seen 2026-12-21: under /ui/ew/ the address counts before the account rows exist.
  const page = String(files["easyweb.td.com/index.html"])
    .replace("<body>", `<body><template id="late">`)
    .replace("</body>", `</template><script>setTimeout(() => document.body.append(document.getElementById("late").content), 3500)</script></body>`);
  files["easyweb.td.com/ui/ew/index.html"] = page;
  const r = await run({ ...td, start: "https://easyweb.td.com/ui/ew/index.html" }, files, { stepMs: 8000 });
  assert.notEqual(r.result.step, "read balances", JSON.stringify(r.result));
  assert.ok(r.result.files.length >= 1, JSON.stringify(r.result));
});

// A browser network error page (chrome-error://) is not a sign-in the person can finish.
const unreachable = ["stopped", "blocked", "site not reachable"];

test("every bank: a start page that cannot load stops at once as not reachable", async () => {
  const files = fx.cibc();
  delete files[cibcHome];
  const r = await run(cibc, files, signInWait);
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], unreachable, JSON.stringify(r.result));
});

test("every bank: a network error page during the sign-in wait is not waited out", async () => {
  const files = fx.cibc();
  files[cibcHome] = html(`<p>Sign on</p><script>setTimeout(() => location.href = "/gone.html", 3000)</script>`);
  const started = Date.now();
  const r = await run(cibc, files, { ...signInWait, waitMs: 60_000 });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], unreachable, JSON.stringify(r.result));
  // Waiting it out would take the whole 60 s; a busy computer slows the 3 s page, never to that.
  assert.ok(Date.now() - started < 55_000, "no wait for a sign-in that cannot happen");
});

test("scotiabank: the account list is reached back through history, not loaded anew", async () => {
  const files = fx.scotiabank();
  const home = "www.scotiaonline.scotiabank.com/index.html";
  // The list stays empty when it is loaded a second time by address.
  files[home] = String(files[home]).replace("<body>", `<body><script>
    if (performance.getEntriesByType("navigation")[0].type === "navigate") {
      if (sessionStorage.listed) document.write("<template>");
      sessionStorage.listed = "1";
    }</script>`);
  const r = await run(scotiabank, files, { stepMs: 3000 });
  assert.equal(r.result.files.length, 2, JSON.stringify(r.result));
});

test("every bank: an unknown dialog is still caught when a known one shows first", async () => {
  const files = fx.scotiabank();
  const home = "www.scotiaonline.scotiabank.com/index.html";
  files[home] = String(files[home]).replace("<body>",
    `<body><div role="dialog" aria-label="Download transactions">d</div><div role="dialog" aria-label="Unlisted thing">CANARY-THING</div>`);
  const r = await run(scotiabank, files, { stepMs: 3000 });
  assert.equal(r.result.reason, "unknown-popup", JSON.stringify(r.result));
});

test("every bank: a saved outline masks address parts that are not plain words", async () => {
  const files = fx.cibc();
  files[cibcHome] = html(`<p>Sign on</p><script>history.replaceState(null, "", "/my-accounts/canarykey/details")</script>`);
  const r = await run(cibc, files, { stepMs: 2000 });
  assert.equal(r.result.status, "stopped", JSON.stringify(r.result));
  const text = await readFile(join(r.shapes, (await ls(r.shapes))[0]), "utf8");
  assert.match(text, /^address: www\.cibconline\.cibc\.com\/my-accounts\/\*\/details$/m);
});

for (const [name, script] of [
  ["appears late", `setTimeout(() => dl.hidden = false, 3500)`],
  ["shows only after Account Details", `details.onclick = (e) => { e.preventDefault(); dl.hidden = false; }`],
] as const) {
  test(`cibc: the download link that ${name} is still used`, async () => {
    const files = fx.cibc();
    files[cibcHome] = String(files[cibcHome]).replace('<a href="/download.html">',
      '<a href="#" id="details">Account Details</a><a id="dl" hidden href="/download.html">').replace("</body>", `<script>${script}</script></body>`);
    const r = await run(cibc, files, { stepMs: 6000 });
    assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  });
}
