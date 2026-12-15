// Check all the provider handoffs without opening a browser.
import assert from "node:assert/strict";
import { access, readFile, readdir } from "node:fs/promises";
import { test } from "node:test";
import { SITES } from "../src/sites/index.ts";
import * as fixtures from "./site-fixtures.ts";

const root = new URL("../../", import.meta.url);
const connectors = new URL("connectors/", root);
const ids = Object.keys(SITES).sort();

test("Rust and Playwright run the same services in the same order", async () => {
  const engine = await readFile(new URL("engine/src/fetch_run.rs", root), "utf8");
  const list = /pub const SERVICES:\s*\[&str;\s*\d+\]\s*=\s*\[([^\]]+)\]/.exec(engine);
  assert.ok(list, "missing SERVICES in fetch_run.rs");
  const order = [...list[1].matchAll(/"([^"]+)"/g)].map(match => match[1]);
  assert.deepEqual(order, Object.keys(SITES));
});

test("scripted connectors, adapters and synthetic sites agree", async () => {
  const scripted: string[] = [];
  for (const file of await readdir(connectors)) {
    if (!file.endsWith(".toml")) continue;
    const config = await readFile(new URL(file, connectors), "utf8");
    if (!/^script\s*=/m.test(config)) continue;
    const id = file.slice(0, -5);
    scripted.push(id);
    assert.ok(config.includes(`script = "fetchers/src/sites/${id}.ts"`), file);
    assert.ok(config.includes(`playbook = "playbooks/${id}.md"`), file);
    await access(new URL(`playbooks/${id}.md`, connectors));
  }
  assert.deepEqual(scripted.sort(), ids);
  assert.deepEqual(Object.keys(fixtures).sort(), ids);
  const modules = await readdir(new URL("fetchers/src/sites/", root));
  const adapters = modules.filter(m => m.endsWith(".ts") && !["common.ts", "index.ts"].includes(m));
  assert.deepEqual(adapters.sort(), ids.map(id => `${id}.ts`).sort());
});

test("every bank has a fixture, browser cases and an offline start page", async () => {
  const dirs = await readdir(new URL("./sites/", import.meta.url), { withFileTypes: true });
  assert.deepEqual(dirs.filter(d => d.isDirectory()).map(d => d.name).sort(), ids);
  for (const [id, build] of Object.entries(fixtures)) {
    assert.equal(SITES[id].id, id);
    const url = new URL(SITES[id].start);
    const path = `${url.host}${url.pathname === "/" ? "/index.html" : `${url.pathname}.html`}`;
    assert.ok(Object.hasOwn(build(), path), id);
    await access(new URL(`./sites/${id}/fixture.ts`, import.meta.url));
    await access(new URL(`./sites/${id}/cases.ts`, import.meta.url));
  }
});
