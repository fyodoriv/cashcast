// The files in no-browser.txt run on every gate. Each must stay free of a browser: it may not
// import playwright-core, run a site (helpers `run`), start the CLI or spawn a process, or
// the gate would start Chrome on a push with no fetchers change. Every listed file must exist.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const here = new URL("./", import.meta.url);
const listed = readFileSync(new URL("no-browser.txt", here), "utf8")
  .split("\n")
  .filter((l) => l.trim() && !l.startsWith("#"));
const BROWSER = [/playwright-core"/, /\brunSite\b/, /\brunContext\b/, /\bexecFile\b/, /\bspawn\b/, /\bimport\([^)]*cases/, /\brun\b[^;]*from "\.\/helpers\.ts"/];

test("no-browser.txt lists real test files that start no browser", () => {
  assert.ok(listed.length >= 4);
  for (const f of listed) {
    assert.match(f, /^[a-z-]+\.test\.ts$/, f);
    const text = readFileSync(new URL(f, here), "utf8");
    for (const re of BROWSER) assert.doesNotMatch(text, re, `${f} looks like a browser test (${re}): take it out of no-browser.txt`);
  }
});
