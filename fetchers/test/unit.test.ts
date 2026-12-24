// Pure helpers: amounts, account digits, file checks, ZIPs and the mask.

import assert from "node:assert/strict";
import { test } from "node:test";
import { Session, lastFour, looksLike, parseCents, parseSats } from "../src/site.ts";
import { mask, maskedShape, uiWord } from "../src/shape.ts";
import { daysBefore } from "../src/sites/common.ts";
import { unzip } from "../src/unzip.ts";
import { CSV, HTML_ERROR, PDF, qfx, zip } from "./helpers.ts";

test("parseCents reads the forms banks print", () => {
  assert.equal(parseCents("$1,234.56"), 123456);
  assert.equal(parseCents("-$12.00"), -1200);
  assert.equal(parseCents("$ -12.00"), -1200);
  assert.equal(parseCents("−7.05"), -705);
  assert.equal(parseCents("(5.00)"), -500);
  assert.equal(parseCents("12.00 CR"), -1200);
  assert.equal(parseCents("CA$0.99"), 99);
  assert.equal(parseCents("Balance\n$10,000.00"), 1000000);
  assert.throws(() => parseCents("—"));
  assert.throws(() => parseCents("$12"));
});

test("parseSats and lastFour", () => {
  assert.equal(parseSats("0.12345678 BTC"), 12345678);
  assert.equal(parseSats("1.5 BTC"), 150000000);
  assert.throws(() => parseSats("12 sats"));
  assert.equal(lastFour("Smart Account 00123-4567"), "4567");
  assert.equal(lastFour("Visa •••• 1234"), "1234");
  assert.throws(() => lastFour("TFSA"));
});

test("looksLike refuses an HTML page under any file name", () => {
  assert.ok(looksLike("qfx", Buffer.from(qfx("1234"))));
  assert.ok(looksLike("qfx", Buffer.from('<?xml version="1.0"?><?OFX OFXHEADER="200"?><OFX></OFX>')));
  assert.ok(!looksLike("qfx", Buffer.from(HTML_ERROR)));
  assert.ok(!looksLike("qfx", Buffer.from("OFXHEADER:100\n<HTML><body>error</body></HTML>")));
  assert.ok(looksLike("csv", Buffer.from(CSV)));
  assert.ok(looksLike("csv", Buffer.from(`﻿${CSV}`)));
  assert.ok(!looksLike("csv", Buffer.from("<!doctype html><html>,</html>")));
  assert.ok(looksLike("pdf", PDF));
  assert.ok(!looksLike("pdf", Buffer.from(HTML_ERROR)));
  assert.ok(looksLike("xlsx", zip({ "a.xml": "<a/>" })));
  assert.ok(!looksLike("zip", Buffer.from(HTML_ERROR)));
});

test("unzip reads stored and deflated entries and skips folders and junk", () => {
  for (const deflate of [true, false]) {
    const out = unzip(zip({ "dir/A.pdf": PDF, "__MACOSX/dir/._A.pdf": "x", ".DS_Store": "x", "b.csv": CSV }, deflate));
    assert.deepEqual(
      out.map((e) => e.name),
      ["A.pdf", "b.csv"],
    );
    assert.deepEqual(out[0].data, PDF);
  }
  assert.throws(() => unzip(Buffer.from(HTML_ERROR)));
});

test("the mask keeps UI words only", () => {
  assert.equal(mask("Jane 1234"), "aaaa 9999");
  assert.ok(uiWord("Download transactions"));
  assert.ok(uiWord("No, thanks"));
  assert.ok(!uiWord("Pay Jane"));
  assert.ok(!uiWord("Chequing 1234"));
  assert.ok(!uiWord("CANARY-PAYEE"));
});

test("daysBefore", () => {
  assert.equal(daysBefore("2026-03-01", 1), "2026-02-28");
  assert.equal(daysBefore("2026-12-06", 90), "2026-09-07");
});

test("a stalled page cannot hide the failed step", async () => {
  const page = { evaluate: () => new Promise(() => {}) } as unknown as Parameters<typeof maskedShape>[0];
  const result = await Promise.race([
    maskedShape(page, 20),
    new Promise((resolve) => setTimeout(() => resolve("stalled"), 250)),
  ]);
  assert.equal(result, "");
});

test("an attended step reports a stop before diagnostics without page text", async (t) => {
  const messages: string[] = [];
  t.mock.method(process.stderr, "write", (message: string) => {
    messages.push(message);
    return true;
  });
  const session = Object.assign(Object.create(Session.prototype) as Session, {
    site: { id: "cibc" }, opts: { headed: true },
  });
  await assert.rejects(session.step("open download form", async () => {
    assert.match(messages.join(""), /starting open download form/);
    throw new Error("CANARY-PAGE");
  }));
  assert.match(messages.join(""), /starting open download form.*stopped at open download form/s);
  assert.doesNotMatch(messages.join(""), /CANARY/);
});

test("a card balance with no sign on its page is written as a size with signed:false", () => {
  const s = Object.assign(Object.create(Session.prototype) as Session, { balances: [], current: "read balances" });
  s.balance("4321", "card", -2000, false);
  s.balance("4322", "card", 7510);
  s.balance("8901", "bank", -500);
  assert.deepEqual(s.balances, [
    { key: "4321", kind: "card", amount: 2000, signed: false },
    { key: "4322", kind: "card", amount: 7510 },
    { key: "8901", kind: "bank", amount: -500 },
  ]);
});

test("looksLike takes the CSV headers the sites send", () => {
  for (const csv of [
    CSV,
    "OLD,REPORT\n",
    "transaction_date,transaction_type,amount\n",
    "Date,Description,Amount\n\nAs of December 1\n",
    '"Date","Amount"\r\n\r\n"As of 2026-12-01"\r\n',
    "Date,Plan,Transaction type,Fund name,Units,Unit price,Amount\n",
    '"Date","Time","Name","Gross"\r\n"12/01/2026","10:00:00","CANARY-PAYEE","-1.00"\r\n',
    "transaction_date,account_number,transaction_type,status,amount,currency\n2026-12-01,XXXX0000,Spend,settled,-1.00,CAD\n",
    "Date;Description;Amount\n2026-12-01;CANARY-PAYEE;-1.00\n",
  ]) assert.ok(looksLike("csv", Buffer.from(csv)), csv);
});

test("looksLike refuses error bodies sent as a CSV", () => {
  for (const body of [
    '{"error":"session expired","code":401}',
    '[{"error":"session expired"},{"code":401}]',
    "Sorry, your session ended.",
    "Sorry, your session ended",
    "Your session has timed out, please sign in again",
    "Update failed, please try later",
    "error,message\n401,expired\n",
    "Sorry, your session ended.\nPlease, sign in again.\n",
    "Unauthorized, please sign in\nTry again later\n",
    "  <html><body>a,b</body></html>",
    "",
  ]) assert.ok(!looksLike("csv", Buffer.from(body)), JSON.stringify(body));
});
