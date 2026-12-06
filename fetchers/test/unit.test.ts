// Pure helpers: amounts, account digits, file checks, ZIPs and the mask.

import assert from "node:assert/strict";
import { test } from "node:test";
import { lastFour, looksLike, parseCents, parseSats } from "../src/site.ts";
import { mask, uiWord } from "../src/shape.ts";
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
