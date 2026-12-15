import assert from "node:assert/strict";
import { test } from "node:test";
import { openSignins } from "../src/open-signins.ts";
import { SITES } from "../src/sites/index.ts";

test("one launch opens every selected provider once, then only the requested retry", () => {
  const calls: string[][] = [];
  const launch = (args: string[]) => { calls.push(args); };
  const ids = Object.keys(SITES);
  openSignins([...ids, "td"], launch);
  assert.deepEqual(calls, [["-a", "Google Chrome", ...ids.map(id => SITES[id].start)]]);
  openSignins(["sunlife"], launch);
  assert.deepEqual(calls[1], ["-a", "Google Chrome", SITES.sunlife.start]);
});

test("empty or invalid selections never launch a partial batch", () => {
  let calls = 0;
  const launch = () => { calls++; };
  openSignins([], launch);
  for (const invalid of ["wise", "constructor", "--args", "https://example.org"]) {
    assert.throws(() => openSignins(["td", invalid], launch), /Unknown provider/);
  }
  assert.equal(calls, 0);
});

test("a launch failure is reported without automatic retries", () => {
  let calls = 0;
  assert.throws(() => openSignins(["td"], () => { calls++; throw new Error("blocked"); }), /blocked/);
  assert.equal(calls, 1);
});
