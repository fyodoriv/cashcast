import assert from "node:assert/strict";
import { test } from "node:test";
import { openInKeptWindow } from "../src/open-signins.ts";

test("an unknown provider is refused before any browser starts", async () => {
  for (const invalid of ["wise", "constructor", "--args", "https://example.org"]) {
    // The executable does not exist: a launch attempt would fail differently.
    await assert.rejects(openInKeptWindow(["td", invalid], "/nonexistent/profile", "/nonexistent/chrome"), /Unknown provider/);
  }
});

test("an empty selection launches nothing", async () => {
  assert.equal(await openInKeptWindow([], "/nonexistent/profile", "/nonexistent/chrome"), true);
});
