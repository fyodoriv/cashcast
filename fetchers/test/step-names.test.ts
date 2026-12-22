// The engine refuses a whole result when its step name has other characters
// (engine/src/fetch_run.rs `parse_line`): the bank's files and balances are then
// lost from the report. Seen on Wealthsimple 2026-12-22 with a name in brackets.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";

const dir = new URL("../src/", import.meta.url);
const files = ["site.ts", ...readdirSync(new URL("sites/", dir)).map((f) => `sites/${f}`)].filter((f) => f.endsWith(".ts"));

test("every step name is one the engine accepts", () => {
  let seen = 0;
  for (const f of files) {
    const text = readFileSync(new URL(f, dir), "utf8");
    for (const m of text.matchAll(/(?:\.(?:step|soft)\(\s*|new Stop\(\s*"[a-z-]+",\s*)(["`])((?:(?!\1).)*)\1/g)) {
      const name = m[2].replace(/\$\{[^}]*\}/g, "10");
      seen++;
      assert.match(name, /^[a-z0-9 -]{1,40}$/, `${f}: ${name}`);
    }
  }
  assert.ok(seen > 30, `only ${seen} names found`);
});
