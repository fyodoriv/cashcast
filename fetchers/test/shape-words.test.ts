// Hypothesis: a control whose text sits in a nested element, or mixes UI words
// with private ones, was blanked whole, so nobody could see which button a page
// had (PayPal Activity, 2026-12-21). Measurement: this file. Success: each UI
// word shows, 0 canaries show. Pivot: any canary shown means mask whole again.
import assert from "node:assert/strict";
import { test } from "node:test";
import { chromium } from "playwright-core";
import { mask, maskedCover, maskedShape, VOCAB } from "../src/shape.ts";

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

// Names in any script: the outline is printed to an agent, so no letter may pass the mask.
test("names in any script never reach the outline or the cover line", async () => {
  const browser = await chromium.launch({
    channel: process.env.CASHCAST_FETCH_CHROME ? undefined : "chrome",
    executablePath: process.env.CASHCAST_FETCH_CHROME || undefined,
    args: ["--use-mock-keychain", "--password-store=basic"],
  });
  try {
    const page = await browser.newPage();
    const names = ["Канарейка", "王小明", "Zoë", "Zoë".normalize("NFD")];
    const all = names.join(" ");
    await page.setContent(`<meta charset="utf-8">
      <h1>Welcome ${all} ９９</h1>
      <table><tr><th>${all}</th></tr><tr><td>${all}</td></tr></table>
      <label>${all}</label>
      <button aria-label="Pay ${all}">Pay Bill May</button>
      <button id="t">Download</button>
      <div role="dialog" aria-label="Offer for ${all}" style="position:fixed;inset:0;background:#fff">${all}</div>`);
    const shape = await maskedShape(page, 10_000);
    const cover = await maskedCover(page.locator("#t"));
    assert.match(shape, /h1 "Welcome aaaaaaaaa aaa aaa/);
    assert.match(shape, /"Pay aaaa aaa"/);
    assert.equal(cover, 'div[role=dialog] "Offer for aaaaaaaaa aaa aaa aaa"');
    for (const text of [shape, cover]) assert.doesNotMatch(text, /Канарейка|王|小|明|Zo|ë|９|Bill/);
  } finally {
    await browser.close();
  }
});

test("mask hides every letter and number, and no kept word is a given name", () => {
  assert.equal(mask("Zoë Петр 王小明 ９"), "aaa aaaa aaa 9");
  assert.equal(mask("Zoë".normalize("NFD")), "aaa");
  assert.deepEqual(["bill", "may", "will", "mark", "grant", "april", "june"].filter((w) => VOCAB.has(w)), []);
});
