// The hazards on each real site script, not only on the generic fake site:
// a page whose links and buttons were renamed (drift) and a session that
// is signed out (a passkey or password wait). Each run must stop, name a
// step, and leave nothing in the inbox or the balances file.

import assert from "node:assert/strict";
import { access, chmod, mkdtemp, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import type { Site } from "../src/site.ts";
import { SITES } from "../src/sites/index.ts";
import { html, ls, promoDialog, qfx, run, type Files } from "./helpers.ts";
import * as fx from "./site-fixtures.ts";

// Tests never reach a real local model; the pop-up cases below start a fake one.
process.env.CASHCAST_POPUP_MODEL = "off";

const BUILD: Record<string, () => Files> = fx;

/** Every link and button label on every page renamed, as after a site redesign. */
function renamed(files: Files): Files {
  const out: Files = {};
  for (const [path, body] of Object.entries(files)) {
    out[path] = typeof body === "string" && path.endsWith(".html")
      ? body.replace(/(<(a|button)\b[^>]*>)[^<]*(<\/\2>)/g, "$1Renamed$3")
      : body;
  }
  return out;
}

/** The site's start page shows a password form, not the signed-in landmark: an expired session. */
function signedOut(id: string, files: Files): Files {
  const url = new URL(SITES[id].start);
  const path = `${url.host}${url.pathname === "/" ? "/index.html" : `${url.pathname}.html`}`;
  assert.ok(path in files, `${id}: no fixture page at ${path}`);
  return {
    ...files,
    [path]: "<html><body><h1>Session expired</h1><label for=p>Password</label><input id=p type=password><button>Continue</button></body></html>",
  };
}

/** The landmarks a step looks for renamed too: headings, labels, table and
 * dialog names, column heads. A redesign that keeps the links but moves the
 * names must still stop the run. */
function landmarksRenamed(files: Files): Files {
  const out: Files = {};
  for (const [path, body] of Object.entries(files)) {
    out[path] = typeof body === "string" && path.endsWith(".html")
      ? body
          .replace(/(<(h[1-6]|label|th)\b[^>]*>)[^<]*(<\/\2>)/g, "$1Moved$3")
          .replace(/aria-label="[^"]*"/g, 'aria-label="Moved"')
      : body;
  }
  return out;
}

/** The start page is signed out at first; the person finishes a passkey after
 * `ms`, and the page reloads signed in (the real page, as in the fixture). */
function passkeyLater(id: string, files: Files, ms: number): Files {
  const url = new URL(SITES[id].start);
  const path = `${url.host}${url.pathname === "/" ? "/index.html" : `${url.pathname}.html`}`;
  const page = files[path];
  assert.ok(typeof page === "string", `${id}: no fixture page at ${path}`);
  const gate = `<script>if (!sessionStorage.getItem("passkey")) {
    document.body.innerHTML = "<h2>Use your passkey</h2><p>Waiting for your device</p>";
    setTimeout(() => { sessionStorage.setItem("passkey", "1"); location.reload(); }, ${ms});
  }</script>`;
  return { ...files, [path]: page.replace("</body>", `${gate}</body>`) };
}

async function nothingSaved(r: Awaited<ReturnType<typeof run>>) {
  assert.deepEqual(await ls(r.inbox), [], JSON.stringify(r.result));
  await assert.rejects(access(r.balances), "a stopped run wrote balances");
}

test("every site stops at a named step when its links and buttons are renamed", { concurrency: 4 }, async (t) => {
  assert.deepEqual(Object.keys(BUILD).sort(), Object.keys(SITES).sort());
  for (const id of Object.keys(BUILD)) {
    await t.test(id, async () => {
      const r = await run(SITES[id], renamed(BUILD[id]()));
      assert.notEqual(r.result.status, "ok", `${id} ran on a renamed page: ${JSON.stringify(r.result)}`);
      assert.ok(["drift", "session", "unknown-popup"].includes(r.result.reason ?? ""), JSON.stringify(r.result));
      assert.match(r.result.step, /^[a-z0-9 -]+$/);
      await nothingSaved(r);
    });
  }
});

test("every site waits for the person when the session is signed out", { concurrency: 4 }, async (t) => {
  for (const id of Object.keys(BUILD)) {
    await t.test(id, async () => {
      const r = await run(SITES[id], signedOut(id, BUILD[id]()), { waitMs: 1500 });
      assert.equal(r.result.status, "waiting", JSON.stringify(r.result));
      assert.equal(r.result.reason, "session");
      await nothingSaved(r);
    });
  }
});

test("every site stops and saves nothing when its headings and labels are renamed", { concurrency: 4 }, async (t) => {
  for (const id of Object.keys(BUILD)) {
    await t.test(id, async () => {
      const r = await run(SITES[id], landmarksRenamed(BUILD[id]()), { waitMs: 1500 });
      assert.notEqual(r.result.status, "ok", `${id} ran with its landmarks renamed: ${JSON.stringify(r.result)}`);
      // The signed-in heading is renamed too, so every site stops at sign in.
      assert.equal(r.result.step, "sign in", JSON.stringify(r.result));
      assert.ok(["drift", "session", "unknown-popup"].includes(r.result.reason ?? ""), JSON.stringify(r.result));
      await nothingSaved(r);
    });
  }
});

test("every site stops after sign in when its labels, column heads, test ids and classes are renamed", { concurrency: 4 }, async (t) => {
  for (const id of Object.keys(BUILD)) {
    await t.test(id, async () => {
      const files: Files = {};
      for (const [path, body] of Object.entries(BUILD[id]())) {
        files[path] = typeof body === "string" && path.endsWith(".html")
          ? body.replace(/(<(label|th)\b[^>]*>)[^<]*(<\/\2>)/g, "$1Moved$3").replace(/(<table\b[^>]*aria-label=)"[^"]*"/g, '$1"Moved"').replace(/data-testid="[^"]*"/g, 'data-testid="moved"').replace(/class="[^"]*"/g, 'class="moved"')
          : body;
      }
      const r = await run(SITES[id], files);
      assert.notEqual(r.result.status, "ok", `${id} ran with its labels renamed: ${JSON.stringify(r.result)}`);
      assert.notEqual(r.result.step, "sign in", `${id} did not get past sign in: ${JSON.stringify(r.result)}`);
      await nothingSaved(r);
    });
  }
});

test("a login dialog the owner cleared cannot block the account page", async () => {
  const files = passkeyLater("cibc", fx.cibc(1200), 4500);
  const path = "www.cibconline.cibc.com/index.html";
  files[path] = String(files[path]).replace("<h2>Use your passkey</h2>",
    "<div role=dialog>Privacy choices</div><h2>Use your passkey</h2>");
  const r = await run(SITES.cibc, files, { headed: true, headless: true, waitMs: 20000 });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal((await ls(r.inbox)).length, 2);
});

test("every site goes on when the person finishes a passkey during the wait", { concurrency: 4 }, async (t) => {
  for (const id of Object.keys(BUILD)) {
    await t.test(id, async () => {
      // The passkey ends after the 3 s step limit, so only the person's wait can reach it.
      const began = Date.now();
      const r = await run(SITES[id], passkeyLater(id, BUILD[id](), 4500), { headed: true, headless: true, stepMs: 3000, waitMs: 20000 });
      assert.ok(Date.now() - began > 4500, `${id} finished before the passkey`);
      assert.equal(r.result.status, "ok", JSON.stringify(r.result));
      assert.ok((await ls(r.inbox)).length > 0, `${id} saved nothing after the passkey`);
    });
  }
});

test("1Password is read only with the scoped token the engine passes, never the desktop app", async () => {
  // A stub `op` that records each call and the unlock setting it was given.
  const bin = await mkdtemp(join(tmpdir(), "cashcast-op-"));
  const calls = join(bin, "calls.txt");
  await writeFile(join(bin, "op"), `#!/bin/sh\necho "bio=$OP_BIOMETRIC_UNLOCK_ENABLED" >> "${calls}"\nprintf x\n`);
  await chmod(join(bin, "op"), 0o755);
  const saved = { path: process.env.PATH, token: process.env.OP_SERVICE_ACCOUNT_TOKEN };
  process.env.PATH = `${bin}:${saved.path}`;
  try {
    delete process.env.OP_SERVICE_ACCOUNT_TOKEN;
    const without = await run(SITES.td, signedOut("td", BUILD.td()), { passwordRef: "op://cashcast-banks/td/password", waitMs: 1500 });
    assert.equal(without.result.status, "waiting", JSON.stringify(without.result));
    assert.equal(without.result.reason, "blocked", JSON.stringify(without.result));
    assert.equal(without.result.step, "sign in");
    await assert.rejects(access(calls), "op ran with no scoped token");
    await nothingSaved(without);

    process.env.OP_SERVICE_ACCOUNT_TOKEN = "ops_CANARY-TEST";
    await run(SITES.td, signedOut("td", BUILD.td()), { passwordRef: "op://cashcast-banks/td/password", waitMs: 1500 });
    assert.equal((await readFile(calls, "utf8")).trim(), "bio=false");
  } finally {
    process.env.PATH = saved.path;
    if (saved.token === undefined) delete process.env.OP_SERVICE_ACCOUNT_TOKEN;
    else process.env.OP_SERVICE_ACCOUNT_TOKEN = saved.token;
  }
});

test("a headed run that the person never finishes stops at sign in and saves nothing", async () => {
  const r = await run(SITES.cibc, passkeyLater("cibc", BUILD.cibc(), 60000), { headed: true, headless: true, waitMs: 1500 });
  assert.equal(r.result.status, "waiting", JSON.stringify(r.result));
  assert.equal(r.result.reason, "session");
  assert.equal(r.result.step, "sign in");
  await nothingSaved(r);
});

// An unknown pop-up and the local model (a fake Ollama on loopback).
const POP = "bank.test";
const popSite: Site = {
  id: "pop",
  start: `https://${POP}/`,
  signedIn: (p) => p.getByRole("heading", { name: /^home$/i }),
  popups: [],
  async run(s) {
    await s.step("download", () =>
      s.download("activity", "qfx", () => s.click(s.page.getByRole("link", { name: /^download$/i }))),
    );
  },
};

async function withModel(label: string, dialog: string) {
  const server = createServer((_req, res) => {
    res.writeHead(200, { "content-type": "application/json" });
    res.end(JSON.stringify({ response: JSON.stringify({ label }) }));
  });
  await new Promise<void>((ok) => server.listen(0, "127.0.0.1", ok));
  const was = { u: process.env.CASHCAST_OLLAMA_URL, m: process.env.CASHCAST_POPUP_MODEL };
  process.env.CASHCAST_OLLAMA_URL = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  process.env.CASHCAST_POPUP_MODEL = "fake";
  try {
    return await run(popSite, {
      [`${POP}/index.html`]: html(`<h1>Home</h1><a href="/export.qfx">Download</a>${dialog}`),
      [`${POP}/export.qfx`]: qfx("4567"),
    });
  } finally {
    for (const [k, v] of [["CASHCAST_OLLAMA_URL", was.u], ["CASHCAST_POPUP_MODEL", was.m]] as const) {
      if (v === undefined) delete process.env[k];
      else process.env[k] = v;
    }
    server.closeAllConnections();
    server.close();
  }
}

test("an unknown promo with a Close button is dismissed when the local model says dismiss", async () => {
  const r = await withModel("dismiss", promoDialog("Rate your visit").replace("No thanks", "Close"));
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), ["pop-activity-2026-12-06.qfx"]);
});

test("the run still stops when the local model says needs-person", async () => {
  const r = await withModel("needs-person", promoDialog("Rate your visit").replace("No thanks", "Close"));
  assert.equal(r.result.status, "stopped");
  assert.equal(r.result.reason, "unknown-popup");
  await nothingSaved(r);
});

test("a dismiss label does not click Accept when no safe close control exists", async () => {
  const accept = promoDialog("Rate your visit").replace("No thanks", "Accept");
  const r = await withModel("dismiss", accept);
  assert.equal(r.result.status, "stopped");
  assert.equal(r.result.reason, "unknown-popup");
  await nothingSaved(r);
});
