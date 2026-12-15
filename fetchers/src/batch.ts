// One attended invocation owns the browser. Each provider owns a temporary
// context, with no shared cookies, password references or saved profiles.
import { mkdir } from "node:fs/promises";
import { join } from "node:path";
import { chromium, type Browser } from "playwright-core";
import { type Options, type Result, runContext, say, type Site } from "./site.ts";

type BatchOptions = Pick<Options, "inbox" | "balances" | "today" | "monthly" | "fixtures" |
  "shapeDir" | "waitMs" | "stepMs" | "chrome">;

function blocked(service: string): Result {
  return { service, status: "stopped", step: "start", reason: "blocked", files: [], balances: 0 };
}

export async function runBatch(sites: Site[], opts: BatchOptions, emit: (result: Result) => void) {
  let browser: Browser;
  try {
    await mkdir(opts.balances, { recursive: true, mode: 0o700 });
    browser = await chromium.launch({
      channel: opts.chrome ? undefined : "chrome",
      executablePath: opts.chrome,
      headless: !!opts.fixtures,
      args: ["--use-mock-keychain", "--password-store=basic"],
      timeout: 60_000,
    });
  } catch {
    for (const site of sites) emit(blocked(site.id));
    return;
  }

  let notified = false;
  const onWait = () => {
    if (notified) return;
    notified = true;
    say("batch", "Finish signing in directly in each Cashcast browser window.", !opts.fixtures);
  };

  try {
    await Promise.all(sites.map(async site => {
      const result = await runContext(site, {
        ...opts, service: site.id, headed: true, onWait,
        balances: join(opts.balances, `${site.id}-balances.json`),
      }, () => browser.newContext({ acceptDownloads: true, serviceWorkers: opts.fixtures ? "block" : "allow" }))
        .catch(() => blocked(site.id));
      emit(result);
    }));
  } finally {
    await browser.close().catch(() => {});
  }
}
