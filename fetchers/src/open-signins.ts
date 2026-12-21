// Attended Mac handoff only. The caller checks browser consent and filters
// the current weekly plan. This invocation owns no profile or saved session.
import { pathToFileURL } from "node:url";
import { homedir } from "node:os";
import { join } from "node:path";
import { launchRealChrome, openTab, passwordManagerInstalled } from "./real-chrome.ts";
import { SITES } from "./sites/index.ts";

/** Hand-off without a script: the sign-in pages open as tabs of the one kept
 * window (it holds the password manager). A window already running in the
 * profile is reused; none is started twice. Nothing attaches. */
export async function openInKeptWindow(ids: string[], profile: string, executable?: string): Promise<boolean> {
  const urls = new Set<string>();
  for (const id of ids) {
    if (!Object.hasOwn(SITES, id)) throw new Error("Unknown provider");
    urls.add(SITES[id].start);
  }
  if (!urls.size) return true;
  const chrome = await launchRealChrome({ profile, urls: [], executable, detach: true });
  for (const url of urls) await openTab(chrome.port, url);
  return passwordManagerInstalled(profile);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [mode, ...ids] = process.argv.slice(2);
  if (mode !== "--regular-chrome" || !ids.length) {
    console.error("Expected --regular-chrome and one or more provider IDs.");
    process.exitCode = 2;
  } else {
    try {
      // `--regular-chrome` is the old flag name. It now opens the kept window.
      const root = process.env.CASHCAST_BROWSER_PROFILES ?? join(homedir(), ".local/state/cashcast/browser");
      const profile = join(root, process.env.CASHCAST_USER ?? "default", "shared");
      const hasPasswords = await openInKeptWindow(ids, profile, process.env.CASHCAST_FETCH_CHROME || undefined);
      if (!hasPasswords) {
        console.error("No password manager in this window yet: install 1Password in it once (Chrome Web Store), then sign in to it.");
      }
    } catch {
      console.error("Could not open the requested sign-ins. Check provider IDs and visible tabs before retrying.");
      process.exitCode = 1;
    }
  }
}
