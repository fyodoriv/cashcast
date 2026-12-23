// E*TRADE: trade, sell, exercise and order pages are money pages. The script never
// opens one, and a click on a link to one stops the run before the page loads.

import assert from "node:assert/strict";
import { test } from "node:test";
import { etrade, ETRADE_MONEY_PAGES } from "../src/sites/etrade.ts";
import type { Site } from "../src/site.ts";
import { ls, run } from "./helpers.ts";
import { etrade as pages } from "./sites/etrade/fixture.ts";

const HOST = "https://us.etrade.com";

test("etrade: money addresses are listed, the addresses seen live are not", () => {
  for (const p of ["/etx/sp/sell/start", "/etx/sp/exercise", "/etx/sp/orders", "/etx/sp/trade", "/etx/pxy/wires", "/etx/hw/transfer"]) {
    assert.ok(ETRADE_MONEY_PAGES.test(HOST + p), `${p} passes`);
  }
  for (const p of ["/home", "/etx/hw/KEY/accountshome", "/etx/sp/stockplan", "/etx/pxy/accountdocs", "/etx/pxy/accountdocs#/documents"]) {
    assert.ok(!ETRADE_MONEY_PAGES.test(HOST + p), `${p} is blocked`);
  }
});

test("etrade: with sell, exercise and order links on the page the run saves its files and clicks none of them", async () => {
  const r = await run(etrade, pages({ sellLinks: true }), { stepMs: 8000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal((await ls(r.inbox)).length, 4);
});

test("etrade: a click on a sell, exercise or order link is refused before its page loads", async () => {
  for (const name of [/^sell shares$/i, /^exercise options$/i, /^open items$/i]) {
    let landed = false;
    const probe: Site = {
      ...etrade,
      async run(s) {
        await s.step("open stock plan", async () => {
          await s.click(s.page.getByRole("link", { name: /stock plan/i }));
        });
        await s.step("money link", async () => {
          await s.click(s.page.getByRole("link", { name }));
          landed = true;
        });
      },
    };
    const r = await run(probe, pages({ sellLinks: true }), { stepMs: 5000 });
    assert.equal(r.result.status, "stopped", `${name}: ${JSON.stringify(r.result)}`);
    assert.equal(landed, false, String(name));
  }
});
