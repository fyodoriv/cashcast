// `node fetchers/src/cli.ts run SERVICE --inbox DIR --balances FILE --profile DIR --today YYYY-MM-DD
//   [--headed] [--monthly] [--fixtures DIR] [--shape-dir DIR] [--wait-seconds N] [--step-seconds N]`
//
// For attended runs use batch ID,ID --headed [--owner-chrome] with a balances directory and no profile.
// Started by `bin/cashcast fetch run`, never by an agent. Password references
// come in the environment (CASHCAST_FETCH_USERNAME_REF, CASHCAST_FETCH_PASSWORD_REF),
// as `op://` references only, never values. It prints one JSON line per provider.

import { runBatch } from "./batch.ts";
import { runOwnerBatch } from "./owner-chrome.ts";
import { dirname } from "node:path";
import { type Options, type Result, runSite } from "./site.ts";
import { SITES } from "./sites/index.ts";

function arg(args: string[], flag: string): string | undefined {
  const i = args.indexOf(flag);
  return i >= 0 ? args[i + 1] : undefined;
}

function refOnly(v: string | undefined): string | undefined {
  if (!v) return undefined;
  // A value that is not a 1Password reference is refused: no password in env.
  if (!v.startsWith("op://")) throw new Error("password settings must be op:// references");
  return v;
}

async function attended(args: string[]) {
  const ids = args[1]?.split(",") ?? [];
  const inbox = arg(args, "--inbox");
  const balances = arg(args, "--balances");
  const today = arg(args, "--today");
  const fixtures = arg(args, "--fixtures");
  const waitMs = Number(arg(args, "--wait-seconds") ?? 600) * 1000;
  const stepMs = Number(arg(args, "--step-seconds") ?? 30) * 1000;
  const profile = arg(args, "--profile");
  if (!args.includes("--headed") || (args.includes("--profile") && !profile) ||
      !ids.length || ids.some(id => !Object.hasOwn(SITES, id)) || new Set(ids).size !== ids.length ||
      !inbox || !balances || !today || !/^\d{4}-\d{2}-\d{2}$/.test(today) ||
      (args.includes("--fixtures") && !fixtures) ||
      !(waitMs > 0 && waitMs <= 600_000) || !(stepMs > 0 && stepMs <= 120_000)) {
    process.stderr.write("Invalid attended batch.\n");
    process.exitCode = 2;
    return;
  }
  for (const name of Object.keys(process.env)) {
    if (name.startsWith("OP_") || /^CASHCAST_FETCH_(OP_TOKEN|USERNAME_REF|PASSWORD_REF)$/.test(name)) {
      delete process.env[name];
    }
  }
  if (args.includes("--owner-chrome")) {
    await runOwnerBatch(ids.map(id => SITES[id]), {
      inbox, balances, today, fixtures, waitMs, stepMs, monthly: args.includes("--monthly"),
      shapeDir: arg(args, "--shape-dir"), stageDir: arg(args, "--stage"),
      attachWaitMs: arg(args, "--attach-seconds") ? Number(arg(args, "--attach-seconds")) * 1000 : undefined,
    }, result => process.stdout.write(JSON.stringify(result) + "\n"));
    return;
  }
  await runBatch(ids.map(id => SITES[id]), {
    inbox, balances, today, fixtures, waitMs, stepMs, profile, monthly: args.includes("--monthly"),
    shapeDir: arg(args, "--shape-dir"), stageDir: arg(args, "--stage"), chrome: process.env.CASHCAST_FETCH_CHROME || undefined,
  }, result => process.stdout.write(JSON.stringify(result) + "\n"));
}

async function main() {
  const args = process.argv.slice(2);
  if (args[0] === "batch") return attended(args);
  if (args[0] !== "run" || !args[1]) {
    process.stderr.write("usage: cli.ts run SERVICE --inbox DIR --balances FILE --profile DIR --today DATE\n");
    process.exit(2);
  }
  const site = SITES[args[1]];
  if (!site) {
    process.stdout.write(`${JSON.stringify({ service: args[1], status: "stopped", step: "start", reason: "error", files: [], balances: 0 })}\n`);
    process.exit(0);
  }
  const need = (flag: string) => {
    const v = arg(args, flag);
    if (!v) {
      process.stderr.write(`missing ${flag}\n`);
      process.exit(2);
    }
    return v;
  };
  const opts: Options = {
    service: site.id,
    inbox: need("--inbox"),
    balances: need("--balances"),
    profile: need("--profile"),
    today: need("--today"),
    headed: args.includes("--headed"),
    monthly: args.includes("--monthly"),
    fixtures: arg(args, "--fixtures"),
    shapeDir: arg(args, "--shape-dir"),
    stageDir: arg(args, "--stage"),
    waitMs: Number(arg(args, "--wait-seconds") ?? (args.includes("--headed") ? 1080 : 300)) * 1000,
    stepMs: Number(arg(args, "--step-seconds") ?? 30) * 1000,
    usernameRef: refOnly(process.env.CASHCAST_FETCH_USERNAME_REF),
    passwordRef: refOnly(process.env.CASHCAST_FETCH_PASSWORD_REF),
    chrome: process.env.CASHCAST_FETCH_CHROME || undefined,
  };
  // A real attended run is one window in the kept profile, like a batch of one.
  if (opts.headed && !opts.fixtures && !opts.headless) {
    const lines: Result[] = [];
    await runBatch([site], {
      inbox: opts.inbox, balances: dirname(opts.balances), today: opts.today, monthly: opts.monthly,
      waitMs: opts.waitMs, stepMs: opts.stepMs, shapeDir: opts.shapeDir, stageDir: opts.stageDir, chrome: opts.chrome, profile: opts.profile,
    }, r => lines.push(r));
    process.stdout.write(`${JSON.stringify(lines[0])}\n`);
    return;
  }
  const result = await runSite(site, opts);
  process.stdout.write(`${JSON.stringify(result)}\n`);
}

main().catch(() => {
  if (process.argv[2] === "batch") {
    process.exitCode = 1;
    return;
  }
  process.stdout.write(`${JSON.stringify({ service: process.argv[3] ?? "", status: "stopped", step: "start", reason: "error", files: [], balances: 0 })}\n`);
});
