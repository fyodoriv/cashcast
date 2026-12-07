// The hazards on each real site script, not only on the generic fake site:
// a page whose links and buttons were renamed (drift) and a session that
// is signed out (a passkey or password wait). Each run must stop, name a
// step, and leave nothing in the inbox or the balances file.

import assert from "node:assert/strict";
import { access } from "node:fs/promises";
import { test } from "node:test";
import { SITES } from "../src/sites/index.ts";
import { ls, run, type Files } from "./helpers.ts";
import * as fx from "./site-fixtures.ts";

const BUILD: Record<string, () => Files> = {
  cibc: fx.cibc, td: fx.td, scotiabank: fx.scotiabank, wealthsimple: fx.wealthsimple,
  sunlife: fx.sunlife, etrade: fx.etrade, casa: fx.casa, paypal: fx.paypal,
};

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
