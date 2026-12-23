import assert from "node:assert/strict";
import { test } from "node:test";
import { SITES } from "../src/sites/index.ts";
import { ls, run } from "./helpers.ts";
import { sunlife } from "./sites/sunlife/fixture.ts";

const FORM = "<!doctype html><html><body><p>CANARY-FUND-SWITCH-FORM</p></body></html>";

test("sunlife: the signed-in address is the landing page seen live", () => {
  assert.deepEqual(SITES.sunlife.signedInAddress, { host: "www.sunnet.sunlife.com", path: "/client-investment-portfolio" });
});

for (const [name, path] of [
  ["change investments", "/GRS_MBR/wca/changeInvestments.html"],
  ["a fund transfer", "/GRS_MBR/wca/fundTransfer.html"],
  ["a withdrawal", "/GRS_MBR/wca/withdrawal.html"],
  ["put money in", "/put-money-in.html"],
] as const) {
  test(`sunlife: our tab never opens ${name}, even when the page asks`, async (t) => {
    const files = sunlife();
    const key = "www.sunnet.sunlife.com/GRS_MBR/wca/transHistoryDetails.html";
    files[key] = String(files[key]).replace("<table", `<script>addEventListener("load", () => { location.href = "${path}" })</script><table`);
    files[`www.sunnet.sunlife.com${path}`] = FORM;
    const said: string[] = [];
    const write = process.stderr.write.bind(process.stderr);
    t.mock.method(process.stderr, "write", (m: string) => (said.push(String(m)), write(m)));
    const r = await run(SITES.sunlife, files, { stepMs: 3000 });
    assert.match(said.join(""), /blocked a page that moves money/, JSON.stringify(r.result));
    // The history was already built: files saved before the block are kept.
    assert.ok((await ls(r.inbox)).some((f) => f.startsWith("sunlife-history-")), JSON.stringify(r.result));
  });
}

test("sunlife: a link to change investments is never clicked and is a named stop", async (t) => {
  const files = sunlife();
  const key = "www.sunnet.sunlife.com/client-investment-portfolio.html";
  files[key] = String(files[key]).replace('href="/plan.html"', 'href="/change-investments.html"');
  files["www.sunnet.sunlife.com/signin/mysunlife/home.wca.html"] = files[key]!;
  const said: string[] = [];
  const write = process.stderr.write.bind(process.stderr);
  t.mock.method(process.stderr, "write", (m: string) => (said.push(String(m)), write(m)));
  const r = await run(SITES.sunlife, files, { stepMs: 3000 });
  assert.deepEqual([r.result.status, r.result.reason], ["stopped", "money-word"], JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), []);
});
