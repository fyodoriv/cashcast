// The start page of the sign-in window. Chrome has no debugging port while the
// person signs in, so cashcast cannot open tabs for them. This local page
// lists each bank as a plain link: one click, one tab, one bank at a time.
// "Done" ends sign-in and starts the hand-over. The page holds only service
// names and public start URLs, never a session, a URL the person visited or a
// balance.
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";

/** Names the person knows the services by. Others show their id. */
export const LABELS: Record<string, string> = {
  td: "TD", cibc: "CIBC", scotiabank: "Scotiabank", paypal: "PayPal", wealthsimple: "Wealthsimple",
  etrade: "E*TRADE", sunlife: "Sun Life", casa: "Casa",
};

export interface LauncherSite { id: string; label: string; start: string }

const esc = (s: string) => s.replace(/[&<>"']/g, c => `&#${c.charCodeAt(0)};`);

export function launcherHtml(sites: LauncherSite[]): string {
  // The link goes through this page's own server, which records the click and
  // redirects. No referrer is sent to the bank.
  const rows = sites.map(s =>
    `<li><a href="/go/${esc(encodeURIComponent(s.id))}" target="_blank" rel="noopener noreferrer" referrerpolicy="no-referrer">${esc(s.label)}</a></li>`).join("");
  return `<!doctype html><meta charset="utf-8"><title>Cashcast sign-in</title>
<style>body{font:16px system-ui;max-width:32rem;margin:3rem auto;padding:0 1rem}
a,button{font:inherit;padding:.5rem 1rem;display:inline-block;margin:.25rem 0}
li{list-style:none}</style>
<h1>Sign in, one bank at a time</h1>
<p>Click a bank. It opens in a new tab. Sign in as you always do, then come back here.</p>
<ol>${rows}</ol>
<p>When every bank is signed in:</p>
<form method="post" action="/done"><button>Done signing in</button></form>`;
}

/** What the person did on the start page. Service ids and times only: no
 * address the person visited is known to the page. */
export interface LauncherEvidence {
  /** Service id -> times (ms) its link was clicked. */
  clicks: Map<string, number[]>;
  /** When Done was clicked (ms); undefined while the person has not clicked it. */
  doneAt?: number;
}

/** Serves the page on 127.0.0.1; `done` resolves when the person clicks Done. */
export async function serveLauncher(sites: LauncherSite[]): Promise<{
  url: string; done: Promise<void>; evidence: LauncherEvidence; close: () => Promise<void>;
}> {
  let finish!: () => void;
  const done = new Promise<void>(r => { finish = r; });
  const evidence: LauncherEvidence = { clicks: new Map() };
  const server: Server = createServer((req, res) => {
    if (req.method === "POST" && req.url === "/done") {
      evidence.doneAt ??= Date.now();
      res.setHeader("content-type", "text/html");
      res.end("<!doctype html><title>Cashcast</title><p>Done. You can leave this window open.");
      finish();
      return;
    }
    const go = req.method === "GET" ? /^\/go\/([^/?]+)$/.exec(req.url ?? "") : null;
    const site = go && sites.find(s => s.id === decodeURIComponent(go[1]!));
    if (site) {
      evidence.clicks.set(site.id, [...(evidence.clicks.get(site.id) ?? []), Date.now()]);
      res.statusCode = 302;
      res.setHeader("location", site.start);
      res.setHeader("referrer-policy", "no-referrer");
      res.end();
      return;
    }
    res.setHeader("content-type", "text/html");
    res.end(launcherHtml(sites));
  });
  await new Promise<void>(r => server.listen(0, "127.0.0.1", r));
  return {
    url: `http://127.0.0.1:${(server.address() as AddressInfo).port}/`,
    done,
    evidence,
    close: () => new Promise<void>(r => { server.closeAllConnections?.(); server.close(() => r()); }),
  };
}
