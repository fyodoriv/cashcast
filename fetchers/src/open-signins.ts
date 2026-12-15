// Attended Mac handoff only. The caller checks browser consent and filters
// the current weekly plan. This invocation owns no profile or saved session.
import { execFileSync } from "node:child_process";
import { pathToFileURL } from "node:url";
import { SITES } from "./sites/index.ts";

export function openSignins(ids: string[], launch: (args: string[]) => void) {
  const urls = new Set<string>();
  for (const id of ids) {
    if (!Object.hasOwn(SITES, id)) throw new Error("Unknown provider");
    const url = SITES[id].start;
    if (new URL(url).protocol !== "https:") throw new Error("Expected HTTPS");
    urls.add(url);
  }
  if (urls.size) launch(["-a", "Google Chrome", ...urls]);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [mode, ...ids] = process.argv.slice(2);
  if (mode !== "--regular-chrome" || !ids.length) {
    console.error("Expected --regular-chrome and one or more provider IDs.");
    process.exitCode = 2;
  } else {
    try {
      openSignins(ids, args => execFileSync("/usr/bin/open", args, { stdio: "ignore" }));
    } catch {
      console.error("Could not open the requested sign-ins. Check provider IDs and visible tabs before retrying.");
      process.exitCode = 1;
    }
  }
}
