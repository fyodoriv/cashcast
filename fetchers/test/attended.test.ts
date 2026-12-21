// Hypothesis: serial sign-ins make one waiting service block every later one.
// Measure with heavy-run node --test fetchers/test/attended.test.ts.
// Success requires two concurrent starts, one verified export despite one
// stalled sign-in, and zero leaked canaries or cross-context cookies.
// Pivot on any missed result, leaked marker or shared provider state.
// Anchor: decision 0018 and fetch_run.rs run loop at a6029b6.
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdtemp, readdir, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { CANARIES, TODAY, serve, signInPage } from "./helpers.ts";
import { td } from "./site-fixtures.ts";
import type { Site } from "../src/site.ts";

const cli = fileURLToPath(new URL("../src/cli.ts", import.meta.url));

test("invalid batches fail before launching or echoing input", async () => {
  for (const args of [["td"], ["td,CANARY-PAGE", "--headed"], ["constructor", "--headed"], ["td,td", "--headed"]]) {
    await assert.rejects(promisify(execFile)(process.execPath, [cli, "batch", ...args,
      "--inbox", "unused", "--balances", "unused", "--today", TODAY, "--fixtures", "unused"]), {
      code: 2, stdout: "", stderr: "Invalid attended batch.\n",
    });
  }
});

test("the batch CLI saves a ready export while two other sign-ins wait", async t => {
  const work = await mkdtemp(join(tmpdir(), "cashcast-attended-"));
  const fixtures = await serve({
    ...td(true),
    "www.scotiaonline.scotiabank.com/index.html": signInPage("CANARY-PAGE", "Sign in"),
    "www.cibconline.cibc.com/index.html": signInPage("CANARY-PAGE", "Sign in"),
  });
  t.after(async () => {
    for (const path of [work, fixtures]) await rm(path, { recursive: true, force: true });
  });
  const inbox = join(work, "inbox");
  const balances = join(work, "balances");
  const { stdout, stderr } = await promisify(execFile)(process.execPath, [
    cli, "batch", "cibc,td,scotiabank", "--headed", "--fixtures", fixtures,
    "--today", TODAY, "--inbox", inbox, "--balances", balances,
    "--shape-dir", join(work, "shapes"), "--wait-seconds", "5",
  ], { timeout: 180_000, env: { ...process.env, CASHCAST_FETCH_PASSWORD_REF: "CANARY-PAGE" } });
  for (const canary of CANARIES) assert.ok(!(stdout + stderr).includes(canary));
  assert.equal(stderr.match(/^cashcast-fetch: batch: Finish signing in/gm)?.length, 1);
  assert.deepEqual(stderr.match(/^cashcast-fetch: \w+: finish signing in$/gm)?.sort(), [
    "cashcast-fetch: cibc: finish signing in",
    "cashcast-fetch: scotiabank: finish signing in",
  ]);
  const results = stdout.trim().split("\n").map(line => JSON.parse(line));
  assert.equal(results.length, 3);
  assert.deepEqual(results.map(r => [r.service, r.status, r.reason]).sort(), [
    ["cibc", "waiting", "session"], ["scotiabank", "waiting", "session"], ["td", "ok", undefined],
  ]);
  assert.deepEqual(await readdir(balances), ["td-balances.json"]);
  const files = await readdir(inbox);
  assert.equal(files.length, 1);
  assert.match(files[0], /^td-.*\.qfx$/);
});

test("with a profile the batch runs every service as a tab of one window", async t => {
  const work = await mkdtemp(join(tmpdir(), "cashcast-shared-"));
  const fixtures = await serve({
    ...td(true),
    "www.cibconline.cibc.com/index.html": signInPage("CANARY-PAGE", "Sign in"),
  });
  t.after(async () => {
    for (const path of [work, fixtures]) await rm(path, { recursive: true, force: true });
  });
  const inbox = join(work, "inbox");
  const balances = join(work, "balances");
  const profile = join(work, "profile");
  const { stdout, stderr } = await promisify(execFile)(process.execPath, [
    cli, "batch", "cibc,td", "--headed", "--fixtures", fixtures, "--profile", profile,
    "--today", TODAY, "--inbox", inbox, "--balances", balances,
    "--shape-dir", join(work, "shapes"), "--wait-seconds", "5",
  ], { timeout: 180_000 });
  for (const canary of CANARIES) assert.ok(!(stdout + stderr).includes(canary));
  assert.equal(stderr.match(/^cashcast-fetch: batch: Finish signing in on each tab/gm)?.length, 1);
  const results = stdout.trim().split("\n").map(line => JSON.parse(line));
  assert.deepEqual(results.map(r => [r.service, r.status, r.reason]).sort(), [
    ["cibc", "waiting", "session"], ["td", "ok", undefined],
  ]);
  assert.deepEqual(await readdir(balances), ["td-balances.json"]);
  assert.match((await readdir(inbox))[0], /^td-.*\.qfx$/);
  // The profile is kept for the next run (it holds the password manager extension).
  assert.ok((await readdir(profile)).includes("Default"));
});

test("both sites run together in one browser with separate cookies", { timeout: 120_000 }, async t => {
  const { runBatch } = await import("../src/batch.ts");
  const work = await mkdtemp(join(tmpdir(), "cashcast-contexts-"));
  const fixtures = await serve({ "bank.test/index.html": "<h1>Ready</h1>" });
  t.after(async () => {
    for (const path of [work, fixtures]) await rm(path, { recursive: true, force: true });
  });
  let release!: () => void;
  const both = new Promise<void>(resolve => { release = resolve; });
  let firstDone!: () => void;
  const firstReport = new Promise<void>(resolve => { firstDone = resolve; });
  const results: string[] = [];
  const timer = setTimeout(() => { release(); firstDone(); }, 60_000);
  t.after(() => clearTimeout(timer));
  const browsers = new Set();
  let started = 0;
  const sites: Site[] = ["alpha", "beta"].map(id => ({
    id, start: "https://bank.test/", popups: [],
    signedIn: p => p.getByRole("heading", { name: "Ready" }),
    async run(s) {
      browsers.add(s.ctx.browser());
      await s.ctx.addCookies([{ name: "provider", value: id, url: s.site.start }]);
      if (++started === 2) release();
      await both;
      assert.equal(started, 2);
      const cookies = await s.ctx.cookies();
      assert.deepEqual(cookies.map(c => c.value), [id]);
      if (id === "alpha") {
        await firstReport;
        assert.deepEqual(results, ["beta-ok"]);
      }
    },
  }));
  await runBatch(sites, {
    fixtures, today: TODAY, inbox: join(work, "inbox"), balances: join(work, "balances"),
    monthly: false, waitMs: 5000, stepMs: 30_000, chrome: process.env.CASHCAST_FETCH_CHROME || undefined,
  }, result => {
    results.push(result.service + "-" + result.status);
    firstDone();
  });
  assert.equal(browsers.size, 1);
  assert.deepEqual(results, ["beta-ok", "alpha-ok"]);
});
