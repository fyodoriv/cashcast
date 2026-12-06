// `node fetchers/src/cli.ts run SERVICE --inbox DIR --balances FILE --profile DIR --today YYYY-MM-DD
//   [--headed] [--monthly] [--fixtures DIR] [--shape-dir DIR] [--wait-seconds N] [--step-seconds N]`
//
// Started by `bin/cashcast fetch run`, never by an agent. Password references
// come in the environment (CASHCAST_FETCH_USERNAME_REF, CASHCAST_FETCH_PASSWORD_REF),
// as `op://` references only, never values. It prints one JSON line.

import { type Options, runSite } from "./site.ts";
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

async function main() {
  const args = process.argv.slice(2);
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
    waitMs: Number(arg(args, "--wait-seconds") ?? 300) * 1000,
    stepMs: Number(arg(args, "--step-seconds") ?? 30) * 1000,
    usernameRef: refOnly(process.env.CASHCAST_FETCH_USERNAME_REF),
    passwordRef: refOnly(process.env.CASHCAST_FETCH_PASSWORD_REF),
    chrome: process.env.CASHCAST_FETCH_CHROME || undefined,
  };
  const result = await runSite(site, opts);
  process.stdout.write(`${JSON.stringify(result)}\n`);
}

main().catch(() => {
  process.stdout.write(`${JSON.stringify({ service: process.argv[3] ?? "", status: "stopped", step: "start", reason: "error", files: [], balances: 0 })}\n`);
});
