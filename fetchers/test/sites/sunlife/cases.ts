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
  const r = await run(SITES.sunlife, sunlife());
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), [`sunlife-history-${D}.csv`]);
  assert.deepEqual(await balances(r.balances), [{ key: "RRSP", kind: "investment", amount: 1234567 }]);
  const csv = await readFile(join(r.inbox, `sunlife-history-${D}.csv`), "utf8");
  assert.match(csv, /^Date,Plan,Transaction type,Fund name,Units,Unit price,Amount\n2026-11-02,/);
});

test("sunlife: monthly adds the newest statement", async () => {
  const r = await run(SITES.sunlife, sunlife(), { monthly: true });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.ok((await ls(r.inbox)).includes(`sunlife-statement-${D}.pdf`));
});

const HOME = "www.sunnet.sunlife.com/signin/mysunlife/home.wca.html";
const TOTAL = [{ key: "RRSP", kind: "investment", amount: 1234567 }];

// Seen 2026-12-20: notices with no usable name covered the signed-in page. One
// with only plain close buttons is dismissed; one with a form field or an
// Accept or Continue button is never closed, and the run stops.
function withNotice(body: string, text = "Survey: CANARY-PAGE") {
  const files = sunlife();
  const notice = `<div role="dialog" style="position:fixed;inset:0;background:#fff;z-index:9"><h1>${text}</h1>${body}</div>`;
  files[HOME] = String(files[HOME]).replace("</body>", notice + "</body>");
  return files;
}

test("sunlife: an unnamed notice with only close buttons is dismissed", async () => {
  const close = `<button type="button" onclick="this.parentElement.remove()">No thanks</button>`;
  const r = await run(SITES.sunlife, withNotice(close));
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await balances(r.balances), TOTAL);
});

// Review 1220 #3: text alone decides. A security notice with only a close
// button stops the run (the local model is off in tests).
test("sunlife: a text-only security notice with only a close button is not closed", async () => {
  const close = `<button type="button" onclick="this.parentElement.remove()">Close</button>`;
  const r = await run(SITES.sunlife, withNotice(close, "Security check: your account was locked. CANARY-PAGE"));
  assert.equal(r.result.status, "stopped", JSON.stringify(r.result));
  assert.equal(r.result.reason, "unknown-popup");
  assert.deepEqual(await ls(r.inbox), []);
});

for (const extra of ["<button>Accept all</button>", "<button>Continue</button>", '<input type="checkbox">']) {
  test(`sunlife: an unnamed notice with ${extra.slice(1, 6)} is not closed`, async () => {
    const close = `<button type="button" onclick="this.parentElement.remove()">Close</button>`;
    const r = await run(SITES.sunlife, withNotice(extra + close));
    assert.equal(r.result.status, "stopped", JSON.stringify(r.result));
    assert.equal(r.result.reason, "unknown-popup");
    assert.deepEqual(await ls(r.inbox), []);
  });
}

// Seen 2026-12-20: no plan-total test id. The value counts only next to a known label.
test("sunlife: with no test id the amount next to the total label is read", async () => {
  const files = sunlife();
  files[HOME] = String(files[HOME]).replace(
    '<p data-testid="plan-total">$12,345.67</p>',
    '<main><div>$1.11 banner</div><div><span>Total investments as of Dec 20, 2026</span><div><span>$12,345.67</span></div></div></main>',
  );
  const r = await run(SITES.sunlife, files);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await balances(r.balances), TOTAL);
});

test("sunlife: dollar amounts with no known label give no balance and the history still downloads", async () => {
  const files = sunlife();
  files[HOME] = String(files[HOME]).replace(
    '<p data-testid="plan-total">$12,345.67</p>',
    "<main><div>Pending $9.99</div><div><span>Something else</span><span>$12,345.67</span></div></main>",
  );
  const r = await run(SITES.sunlife, files);
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await balances(r.balances), []);
  assert.deepEqual(await ls(r.inbox), [`sunlife-history-${D}.csv`]);
});
