// The money block for one tab of ours. `page.route` (site.ts) stops the first
// address of a load only: Playwright never calls it for a redirect hop. So this
// pauses every document answer over CDP and drops a redirect to a blocked
// address before Chrome sends it. It also skips service workers for this tab,
// and keeps pop-ups in the tab: a new window's first load starts before any
// guard can attach to it.
//
// Lifecycle: the CDP session and the init script belong to the tab and end with it.

import type { Page } from "playwright-core";
import { onTabSessions } from "./cdp-tab.ts";

/** Likely transfer, payment, bill and move-money pages: a whole path segment
 * (so `TransferInFromNorthStarServlet`, TD's card download path, passes) or a
 * servlet named for one. Our own list: none of these was seen on a bank. */
export const MONEY_PAGES = /\/(?:(?:e-?)?transfers?|payments?|pay|pay-?bills?|bill-?pay(?:ments?)?|bills?(?:-payments?)?|move-?money|money-?transfers?|send-?money|sendmoney|money|interac|wires?)(?:\.[a-z]+)?(?=[\/?#]|$)|\/(?!TransferInFromNorthStarServlet)[^\/?#]*(?:transfer|payment|billpay)[^\/?#]*servlet/i;

/** Words a control that moves money carries, in its text, label or address. */
export const MONEY_WORDS = /\b(?:e-?transfers?|transfers?|pay|pays|paying|payments?|bills?|send|sending|move[\s-]?money|interac)\b/i;

/** TD's hand-over to its older card site: "Transfer" in the name, no money moved. */
const KNOWN_DOWNLOAD_PATH = /\/TransferInFromNorthStarServlet$/;

/** True when a control must not be clicked. `money` is the bank's address list. */
export function namesMoney(control: { text: string; label: string; href: string }, money: RegExp, base: string): boolean {
  if (MONEY_WORDS.test(control.text) || MONEY_WORDS.test(control.label)) return true;
  if (!control.href) return false;
  let url: URL;
  try {
    url = new URL(control.href, base);
  } catch {
    return true;
  }
  if (KNOWN_DOWNLOAD_PATH.test(url.pathname)) return false;
  const path = url.pathname + url.hash;
  return money.test(url.origin + path) || MONEY_WORDS.test(path);
}

/** Pop-ups stay in this tab. `blob:` and `data:` documents are not opened: the
 * blob hook already holds the file. */
const SAME_TAB = `(() => {
  window.open = (url) => {
    if (url && !/^(blob|data|about):/i.test(String(url))) location.assign(url);
    return null;
  };
  const keep = (e) => {
    const t = e.target && e.target.closest ? e.target.closest("a[target], area[target], form[target]") : null;
    if (t) t.target = "_self";
    if (e.submitter && e.submitter.formTarget) e.submitter.formTarget = "_self";
  };
  // A detached link's click() and form.submit() fire no event on the window.
  const { click } = HTMLElement.prototype;
  HTMLAnchorElement.prototype.click = function () {
    if (this.target) this.target = "_self";
    click.call(this);
  };
  const { submit } = HTMLFormElement.prototype;
  HTMLFormElement.prototype.submit = function () {
    if (this.target) this.target = "_self";
    submit.call(this);
  };
  addEventListener("click", keep, true);
  addEventListener("submit", keep, true);
  addEventListener("DOMContentLoaded", () => {
    for (const b of document.querySelectorAll("base[target]")) b.removeAttribute("target");
  });
})();`;

export async function guardRedirects(page: Page, money: RegExp, onBlock: () => void) {
  await page.addInitScript(SAME_TAB);
  await onTabSessions(page, async (cdp) => {
    cdp.on("Fetch.requestPaused", (e) => {
      const { requestId } = e;
      const location = e.responseHeaders?.find((h) => h.name.toLowerCase() === "location")?.value;
      const status = e.responseStatusCode ?? 0;
      let next: string | undefined;
      try {
        if (location && status >= 300 && status < 400) next = new URL(location, e.request.url).href;
      } catch {
        next = location; // an address we cannot parse is matched as written
      }
      if (next && money.test(next)) {
        onBlock();
        // "Aborted" leaves the current page on screen. (A 204 answer here does
        // not: Chrome still follows the redirect.)
        void cdp.send("Fetch.failRequest", { requestId, errorReason: "Aborted" }).catch(() => {});
      } else void cdp.send("Fetch.continueRequest", { requestId }).catch(() => {});
    });
    await cdp.send("Network.enable");
    await cdp.send("Network.setBypassServiceWorker", { bypass: true });
    await cdp.send("Fetch.enable", { patterns: [{ urlPattern: "*", resourceType: "Document", requestStage: "Response" }] });
  });
}
