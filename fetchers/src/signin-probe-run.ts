// Runs the sign-in probe in four Chromes and prints the diff table.
//   node src/signin-probe-run.ts            (needs Google Chrome, opens scratch windows)
// a: the sign-in window as cashcast starts it, nothing attached
// b: a plus Playwright attached over the debugging port (as the batch does)
// c: Chrome with no extra flags (the baseline: an ordinary browser)
// d: Chrome started by Playwright `chromium.launch` (the old batch path)
// Every run uses a fresh scratch profile. Nothing private is read.
import { spawn } from "node:child_process";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { CHROME_APP, launchRealChrome, attachToTab } from "./real-chrome.ts";
import { diffProbes, serveProbe, type Probe } from "./signin-probe.ts";

const HOOK = `(() => { const keep = (window.__cashcastPdfs = []); const make = URL.createObjectURL;
  URL.createObjectURL = function (o) { if (o instanceof Blob) keep.push(o); return make.call(URL, o); }; })();`;

export async function runAll(): Promise<Record<string, Probe>> {
  const srv = await serveProbe();
  const scratch = await mkdtemp(join(tmpdir(), "cashcast-probe-"));
  const url = (run: string) => `${srv.origin}/?run=${run}`;
  try {
    {
      const c = await launchRealChrome({ profile: join(scratch, "a"), urls: [url("a")] });
      await srv.waitFor("a"); await c.close();
    }
    {
      const c = await launchRealChrome({ profile: join(scratch, "b"), urls: ["about:blank"] });
      const { browser, page, context } = await attachToTab(c.port);
      await context.addInitScript(HOOK);
      await page.goto(url("b"));
      await srv.waitFor("b"); await browser.close(); await c.close();
    }
    {
      const child = spawn(CHROME_APP, [`--user-data-dir=${join(scratch, "c")}`, "--no-first-run", url("c")], { stdio: "ignore" });
      await srv.waitFor("c"); child.kill("SIGTERM");
    }
    {
      const browser = await chromium.launch({ executablePath: CHROME_APP, headless: false,
        args: ["--use-mock-keychain", "--password-store=basic"] });
      const ctx = await browser.newContext(); await ctx.addInitScript(HOOK);
      await (await ctx.newPage()).goto(url("d"));
      await srv.waitFor("d"); await browser.close();
    }
    return Object.fromEntries(srv.results);
  } finally {
    await srv.close(); await rm(scratch, { recursive: true, force: true });
  }
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const r = await runAll();
  for (const [x, y] of [["a", "c"], ["b", "c"], ["d", "c"], ["a", "b"]]) {
    console.log(`\n## diff ${x} vs ${y}`);
    const d = diffProbes(r[x]!, r[y]!);
    if (!d.length) console.log("(empty)");
    for (const e of d) console.log(`${e.key}\n  ${x}: ${JSON.stringify(e.a)}\n  ${y}: ${JSON.stringify(e.b)}`);
  }
}
