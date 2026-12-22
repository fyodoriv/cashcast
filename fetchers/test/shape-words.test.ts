// Hypothesis: a control whose text sits in a nested element, or mixes UI words
// with private ones, was blanked whole, so nobody could see which button a page
// had (PayPal Activity, 2026-12-21). Measurement: this file. Success: each UI
// word shows, 0 canaries show. Pivot: any canary shown means mask whole again.
import assert from "node:assert/strict";
import { test } from "node:test";
import { chromium } from "playwright-core";
import { maskedShape } from "../src/shape.ts";

test("the outline shows UI words of nested and mixed controls, never private words", async () => {
  const browser = await chromium.launch({
    channel: process.env.CASHCAST_FETCH_CHROME ? undefined : "chrome",
    executablePath: process.env.CASHCAST_FETCH_CHROME || undefined,
    args: ["--use-mock-keychain", "--password-store=basic"],
  });
  try {
    const page = await browser.newPage();
    await page.setContent(`
      <button><span></span><span>Download Statement</span></button>
      <a href="#"><div>Statements for CANARYNAME 4321</div></a>
      <h1>Welcome CANARYNAME</h1>
      <label>Date range</label>
      <button aria-label="Pay CANARYNAME $12.34"><b>CANARYNAME</b></button>
      <div>Download CANARYNAME balance</div>`);
    const shape = await maskedShape(page, 10_000);
    assert.match(shape, /"Download Statement"/);
    assert.match(shape, /"Statements for aaaaaaaaaa 9999"/);
    assert.match(shape, /h1 "Welcome aaaaaaaaaa"/);
    assert.match(shape, /label "Date range"/);
    assert.match(shape, /aria="Pay aaaaaaaaaa \$99\.99"/);
    // Plain page text stays masked whole, UI word or not.
    assert.match(shape, /div "aaaaaaaa aaaaaaaaaa aaaaaaa"/);
    assert.doesNotMatch(shape, /CANARY|4321|12\.34/i);
  } finally {
    await browser.close();
  }
});
