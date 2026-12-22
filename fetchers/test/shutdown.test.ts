// How a run ends: no tab opens after a stop, no bank file stays in the temp
// folder, and a run that saved nothing never says "ok".
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdir, mkdtemp, readdir, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { ownTabs } from "../src/owner-chrome.ts";
import { sweepStages, type Site } from "../src/site.ts";
import { balances, html, run } from "./helpers.ts";

test("no tab is opened once the stop began", async () => {
  let created = 0;
  const tabs = ownTabs(async () => { created++; return { close: async () => {} } as never; });
  await tabs.stop();
  await assert.rejects(tabs.open(), /stopping/);
  assert.equal(created, 0);
});

test("a tab Chrome never hands over cannot hold the stop", async () => {
  const tabs = ownTabs(() => new Promise(() => {}), 50);
  void tabs.open().catch(() => {});
  // A kept timer: the test must fail, not sit idle, when the stop hangs.
  let timer: NodeJS.Timeout | undefined;
  const late = new Promise((r) => { timer = setTimeout(r, 2000, "hung"); });
  const got = await Promise.race([tabs.stop(), late]);
  clearTimeout(timer);
  assert.notEqual(got, "hung");
});

for (const signal of ["SIGINT", "SIGTERM"] as const) {
  test(`${signal} leaves no bank file in the temp folder`, async (t) => {
    const temp = await mkdtemp(join(tmpdir(), "cashcast-shutdown-"));
    t.after(() => rm(temp, { recursive: true, force: true }));
    const script = `
      import { readdirSync, writeFileSync } from "node:fs";
      import { join } from "node:path";
      const { runContext } = await import(${JSON.stringify(new URL("../src/site.ts", import.meta.url).href)});
      setInterval(() => {}, 1000);
      await runContext({ id: "x", start: "", signedIn: () => {}, popups: [], run: async () => {} }, { headed: false }, () => {
        const stage = readdirSync(process.env.TMPDIR).find((n) => n.startsWith("cashcast-fetch-"));
        writeFileSync(join(process.env.TMPDIR, stage, "x.qfx"), "CANARY-PAYEE");
        process.stdout.write("staged");
        return new Promise(() => {});
      });`;
    const child = spawn(process.execPath, ["--input-type=module", "-e", script], { env: { ...process.env, TMPDIR: temp } });
    const gone = new Promise((r) => child.once("exit", r));
    await new Promise((r, no) => { child.stdout.once("data", r); child.once("exit", () => no(new Error("died early"))); });
    child.kill(signal);
    await gone;
    assert.deepEqual(await readdir(temp), []);
  });
}

test("the next run removes folders a killed run left, never a live run's", async (t) => {
  const temp = await mkdtemp(join(tmpdir(), "cashcast-shutdown-"));
  t.after(() => rm(temp, { recursive: true, force: true }));
  // 999999999 is above every pid limit: no such process.
  const names = ["cashcast-fetch-999999999-AAAAAA", `cashcast-fetch-${process.pid}-BBBBBB`, "cashcast-fx-keep"];
  for (const n of names) {
    await mkdir(join(temp, n));
    await writeFile(join(temp, n, "f.qfx"), "CANARY-PAYEE");
  }
  await sweepStages(temp);
  assert.deepEqual((await readdir(temp)).sort(), [names[1], names[2]].sort());
});

test("a run stages in the given folder, private, and removes only its own subfolder", async (t) => {
  const temp = await mkdtemp(join(tmpdir(), "cashcast-shutdown-"));
  t.after(() => rm(temp, { recursive: true, force: true }));
  const downloads = join(temp, "downloads");
  const dead = "cashcast-fetch-999999999-td-AAAAAA";
  const alive = `cashcast-fetch-${process.pid}-td-BBBBBB`;
  await mkdir(join(downloads, dead), { recursive: true });
  await mkdir(join(downloads, alive));
  await mkdir(join(downloads, "keep"));
  const seen: { own: string[]; modes: number[] } = { own: [], modes: [] };
  const site: Site = {
    id: "empty",
    start: "https://bank.test/",
    signedIn: (p) => p.getByRole("heading"),
    popups: [],
    async run(s) {
      await s.save("rows", "qfx", Buffer.from("OFXHEADER:100\n<OFX></OFX>"));
      seen.own = (await readdir(downloads)).filter((n) => n.startsWith(`cashcast-fetch-${process.pid}-empty-`));
      const dir = join(downloads, seen.own[0]);
      for (const p of [downloads, dir, join(dir, (await readdir(dir))[0])]) seen.modes.push((await stat(p)).mode & 0o777);
    },
  };
  const r = await run(site, { "bank.test/index.html": html("<h1>Home</h1>") }, { stageDir: downloads });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal(seen.own.length, 1);
  assert.deepEqual(seen.modes, [0o700, 0o700, 0o600]);
  assert.deepEqual((await readdir(downloads)).sort(), [alive, "keep"].sort());
});

test("a run that saved no file says why, never ok, and keeps its balances", async () => {
  const site: Site = {
    id: "empty",
    start: "https://bank.test/",
    signedIn: (p) => p.getByRole("heading"),
    popups: [],
    async run(s) { s.balance("4321", "bank", 100); },
  };
  const r = await run(site, { "bank.test/index.html": html("<h1>Home</h1>") });
  assert.deepEqual([r.result.status, r.result.reason, r.result.step], ["stopped", "no-files", "nothing to download"], JSON.stringify(r.result));
  assert.equal((await balances(r.balances)).length, 1);
});
