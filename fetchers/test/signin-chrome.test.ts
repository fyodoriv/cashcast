// Hypothesis: the sign-in window differs from an ordinary Chrome only by the open
// debugging port (`navigator.webdriver` is true), and signing in with no port
// then handing over keeps the bank session and the device cookies.
// Measure with node --test fetchers/test/signin-chrome.test.ts (opens scratch
// Chrome windows with fresh profiles; no bank, nothing private).
// Success: probe diff empty (no-port window vs no flags), a cookie set in run 1
// is read in run 2, the session cookie survives the hand-over, the profile
// folder is never cleared.
// Pivot: any other probe difference, or a lost cookie: the cause is device
// trust, not detection; keep only the profile persistence.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import {
  CHROME_APP, chromeArgv, connectBrowser, handOver, KEYCHAIN_FLAGS, launchRealChrome, launchSignInChrome, openTab,
} from "../src/real-chrome.ts";
import { launcherHtml, serveLauncher } from "../src/signin-launcher.ts";
import { diffProbes, serveProbe } from "../src/signin-probe.ts";

const chrome = existsSync(CHROME_APP) ? {} : { skip: "Google Chrome is not installed" };

test("argv: the sign-in window has no debugging port and no automation flag", () => {
  const argv = chromeArgv({ profile: "/p", urls: ["http://127.0.0.1:1/"], port: false });
  assert.ok(!argv.some(a => a.startsWith("--remote-debugging")));
  for (const bad of ["--enable-automation", "--disable-extensions", "--headless", "--disable-blink-features",
    "--user-agent", "--remote-debugging-pipe"]) assert.ok(!argv.some(a => a.startsWith(bad)), bad);
  for (const flag of KEYCHAIN_FLAGS) assert.ok(argv.includes(flag), flag);
});

test("argv: the hand-over has a port, the same keychain flags and restores the tabs", () => {
  const shut = chromeArgv({ profile: "/p", urls: [], port: false });
  const over = chromeArgv({ profile: "/p", urls: [], restore: true });
  assert.ok(over.includes("--remote-debugging-port=0"));
  assert.ok(over.includes("--restore-last-session"));
  // One profile, one cookie key: both launches pass the same keychain flags and profile.
  for (const a of [...KEYCHAIN_FLAGS, "--user-data-dir=/p"]) assert.ok(shut.includes(a) && over.includes(a), a);
});

test("launcher page lists each bank as a link and holds nothing else", () => {
  const html = launcherHtml([
    { id: "td", label: "TD <b>", start: "https://easyweb.td.com/" },
    { id: "cibc", label: "CIBC", start: "https://www.cibconline.cibc.com/" },
  ]);
  assert.equal(html.match(/<a href=/g)?.length, 2);
  assert.ok(!html.includes("<b>"), "labels are escaped");
  assert.ok(!/<script/i.test(html), "no script: nothing runs on the page");
});

test("launcher: a bank link records the click and redirects without a referrer", async () => {
  const l = await serveLauncher([
    { id: "td", label: "TD", start: "https://easyweb.td.com/" },
    { id: "cibc", label: "CIBC", start: "https://www.cibconline.cibc.com/" },
  ]);
  try {
    const hit = await fetch(`${l.url}go/td`, { redirect: "manual" });
    assert.equal(hit.status, 302);
    assert.equal(hit.headers.get("location"), "https://easyweb.td.com/");
    assert.equal(hit.headers.get("referrer-policy"), "no-referrer");
    assert.deepEqual([...l.evidence.clicks.keys()], ["td"], "only the clicked bank is recorded");
    assert.equal(l.evidence.doneAt, undefined);
    assert.equal((await fetch(`${l.url}go/unknown`, { redirect: "manual" })).status, 200, "an unknown id shows the page");
    await fetch(`${l.url}done`, { method: "POST" });
    assert.ok(l.evidence.doneAt, "Done is timed");
  } finally {
    await l.close();
  }
});

test("launcher: Done resolves once, from a click on the local page", async () => {
  const l = await serveLauncher([{ id: "td", label: "TD", start: "https://easyweb.td.com/" }]);
  let done = false;
  void l.done.then(() => { done = true; });
  assert.equal((await fetch(l.url)).status, 200);
  await new Promise(r => setTimeout(r, 50));
  assert.equal(done, false);
  assert.equal((await fetch(`${l.url}done`, { method: "POST" })).status, 200);
  await l.done;
  await l.close();
});

test("probe: the no-port sign-in window looks like a Chrome with no flags", chrome, async () => {
  const srv = await serveProbe();
  const scratch = await mkdtemp(join(tmpdir(), "cashcast-probe-"));
  try {
    const win = await launchSignInChrome({ profile: join(scratch, "a"), urls: [`${srv.origin}/?run=a`] });
    await srv.waitFor("a");
    await win.quit();
    const base = spawn(CHROME_APP, [`--user-data-dir=${join(scratch, "c")}`, "--no-first-run", `${srv.origin}/?run=c`], { stdio: "ignore" });
    await srv.waitFor("c");
    base.kill("SIGTERM");
    assert.deepEqual(diffProbes(srv.results.get("a")!, srv.results.get("c")!), []);
    assert.equal(srv.results.get("a")!["nav.webdriver"], false);
  } finally {
    await srv.close();
    await rm(scratch, { recursive: true, force: true });
  }
});

test("probe: a window with a debugging port reports webdriver true (the measured cause)", chrome, async () => {
  const srv = await serveProbe();
  const scratch = await mkdtemp(join(tmpdir(), "cashcast-probe-"));
  try {
    const c = await launchRealChrome({ profile: join(scratch, "p"), urls: [`${srv.origin}/?run=p`] });
    await srv.waitFor("p");
    await c.close();
    assert.equal(srv.results.get("p")!["nav.webdriver"], true);
  } finally {
    await srv.close();
    await rm(scratch, { recursive: true, force: true });
  }
});

test("hand-over keeps the session cookie, the device cookie and the profile; a later run keeps the device cookie", chrome, async () => {
  const srv = await serveProbe();
  const profile = await mkdtemp(join(tmpdir(), "cashcast-keep-"));
  const marker = join(profile, "cashcast-marker.txt");
  try {
    await writeFile(marker, "kept");
    // Run 1: the person signs in with no port; the page sets both cookies.
    const win = await launchSignInChrome({ profile, urls: [`${srv.origin}/?run=r1`] });
    await srv.waitFor("r1");
    // Hand-over: clean quit, then the same profile with a port and the tabs restored.
    const over = await handOver(win, { profile });
    await openTab(over.port, `${srv.origin}/?run=r2`);
    await srv.waitFor("r2");
    await over.close();
    // Run 3: a new launch of the kept profile, no restore.
    const again = await launchRealChrome({ profile, urls: [`${srv.origin}/?run=r3`] });
    await srv.waitFor("r3");
    await again.close();
    const seen = (run: string) => srv.loads.filter(l => l.run === run).at(-1)?.cookies;
    assert.deepEqual(seen("r1"), [], "run 1 starts with no cookies");
    assert.deepEqual(seen("r2"), ["probe_kept", "probe_session"], "session and device cookies survive the hand-over");
    assert.ok((seen("r3") ?? []).includes("probe_kept"), "a device cookie from run 1 is read in run 3");
    assert.equal(await readFile(marker, "utf8"), "kept", "nothing clears the profile folder");
  } finally {
    await srv.close();
    await rm(profile, { recursive: true, force: true });
  }
});

test("hand-over with several restored tabs still attaches (a sleeping tab stalled the attach)", { timeout: 90_000, ...chrome }, async () => {
  const srv = await serveProbe();
  const profile = await mkdtemp(join(tmpdir(), "cashcast-restore-"));
  try {
    const win = await launchSignInChrome({
      profile, urls: [`${srv.origin}/?run=t1`, `${srv.origin}/?run=t2`, `${srv.origin}/?run=t3`],
    });
    await new Promise(r => setTimeout(r, 3000));
    const over = await handOver(win, { profile });
    const started = Date.now();
    const { browser, context } = await connectBrowser(over.port);
    const ms = Date.now() - started;
    assert.ok(ms < 20_000, `attached in ${ms} ms`);
    assert.ok(context.pages().length >= 3, "the restored tabs are there");
    await browser.close();
    await over.close();
  } finally {
    await srv.close();
    await rm(profile, { recursive: true, force: true });
  }
});
