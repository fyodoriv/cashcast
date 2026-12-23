// The command the engine starts: one JSON line on stdout with fixed words and
// counts. The leak test runs every site (weekly and monthly) and a failing
// run, and finds no canary string anywhere but the inbox files and the
// balances file (which holds keys and numbers only).

import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdtemp, readdir, readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { CANARIES, serve, TODAY, type Files } from "./helpers.ts";
import * as fx from "./site-fixtures.ts";

const CLI = fileURLToPath(new URL("../src/cli.ts", import.meta.url));
const REASONS = ["drift", "unknown-popup", "session", "wrong-file", "blocked", "timeout", "error"];

interface Out {
  stdout: string;
  stderr: string;
  work: string;
}

async function cli(service: string, files: Files, flags: string[] = [], env: Record<string, string> = {}): Promise<Out> {
  const fixtures = await serve(files);
  const work = await mkdtemp(join(tmpdir(), "cashcast-cli-"));
  const args = [
    CLI,
    "run",
    service,
    "--inbox",
    join(work, "inbox"),
    "--balances",
    join(work, "balances.json"),
    "--profile",
    join(work, "profile"),
    "--today",
    TODAY,
    "--fixtures",
    fixtures,
    "--shape-dir",
    join(work, "shapes"),
    "--wait-seconds",
    "3",
    "--step-seconds",
    "3",
    ...flags,
  ];
  return new Promise((resolve) => {
    execFile(process.execPath, args, { env: { ...process.env, ...env }, timeout: 120_000 }, (_e, stdout, stderr) =>
      resolve({ stdout, stderr, work }),
    );
  });
}

function line(out: Out) {
  const lines = out.stdout.trim().split("\n");
  assert.equal(lines.length, 1, out.stdout);
  const r = JSON.parse(lines[0]);
  assert.deepEqual(Object.keys(r).sort().filter((k) => k !== "reason"), ["balances", "files", "service", "status", "step"]);
  assert.ok(["ok", "waiting", "stopped"].includes(r.status));
  if (r.reason !== undefined) assert.ok(REASONS.includes(r.reason), r.reason);
  for (const f of r.files) assert.match(f.name, /^[a-z]+-[a-z0-9-]+-\d{4}-\d{2}-\d{2}\.(qfx|csv|pdf|xlsx)$/);
  return r;
}

function noCanary(where: string, text: string) {
  for (const c of CANARIES) assert.ok(!text.includes(c), `${c} in ${where}`);
}

const SERVICES = Object.keys(fx) as (keyof typeof fx)[];

test("leak test: no canary outside the inbox and balance files", { concurrency: 4 }, async (t) => {
  for (const svc of SERVICES) {
    for (const monthly of [false, true]) {
      await t.test(`${svc}${monthly ? " monthly" : ""}`, async () => {
        const out = await cli(svc, fx[svc](), monthly ? ["--monthly"] : []);
        const r = line(out);
        assert.equal(r.status, "ok", out.stdout);
        noCanary("stdout", out.stdout);
        noCanary("stderr", out.stderr);
        const bal = await readFile(join(out.work, "balances.json"), "utf8");
        noCanary("balances", bal);
        for (const b of JSON.parse(bal)) {
          // `signed` may only say "false", and only for a card: the page showed no owed or credit.
          assert.deepEqual(Object.keys(b).sort().filter((k) => k !== "signed"), ["amount", "key", "kind"]);
          if ("signed" in b) assert.deepEqual([b.kind, b.signed], ["card", false]);
          // Account digits stay in the balance file, never on the way out.
          if (/^\d{4}$/.test(b.key)) assert.ok(!(out.stdout + out.stderr).includes(b.key), `${svc}: account digits printed`);
        }
        // The canaries did travel: they are in the downloaded files only.
        const inbox = await readdir(join(out.work, "inbox"));
        assert.equal(inbox.length, r.files.length);
      });
    }
  }
});

test("a failing run prints only fixed words and saves a masked shape", async () => {
  const files = fx.cibc();
  const home = "www.cibconline.cibc.com/index.html";
  files[home] = String(files[home]).replace(">Download transactions<", ">Get CANARY-PAGE<");
  const out = await cli("cibc", files);
  const r = line(out);
  assert.deepEqual([r.status, r.reason, r.step], ["stopped", "drift", "open download form"]);
  noCanary("stdout", out.stdout);
  noCanary("stderr", out.stderr);
  const shape = await readFile(join(out.work, "shapes", (await readdir(join(out.work, "shapes"))).find((n) => n.startsWith(`cibc-${TODAY}-`))!), "utf8");
  noCanary("shape", shape);
  assert.ok(!/1,000\.00|7890|1234/.test(shape), "amount or account digits in the shape");
  await assert.rejects(readdir(join(out.work, "inbox")));
});

test("a password setting that is not an op:// reference is refused, unused", async () => {
  const out = await cli("cibc", fx.cibc(), [], { CASHCAST_FETCH_PASSWORD_REF: "hunter2-CANARY-PAGE" });
  const r = line(out);
  assert.deepEqual([r.status, r.reason], ["stopped", "error"]);
  noCanary("stdout", out.stdout);
  noCanary("stderr", out.stderr);
});

test("an unknown service stops with error", async () => {
  const r = line(await cli("nobank", {}));
  assert.deepEqual([r.service, r.status, r.reason], ["nobank", "stopped", "error"]);
});
