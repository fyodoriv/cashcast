// The money block for one tab of ours. `page.route` (site.ts) stops the first
// address of a load only: Playwright never calls it for a redirect hop. So this
// pauses every document answer over CDP and drops a redirect to a blocked
// address before Chrome sends it. It also skips service workers for this tab,
// and keeps pop-ups in the tab: a new window's first load starts before any
// guard can attach to it.
//
// Lifecycle: the CDP session and the init script belong to the tab and end with it.

import type { Page } from "playwright-core";

/** Likely transfer, payment, bill and move-money pages: a whole path segment
 * (so `TransferInFromNorthStarServlet`, TD's card download path, passes) or a
 * servlet named for one. Our own list: none of these was seen on a bank. */
export const MONEY_PAGES = /\/(?:(?:e-?)?transfers?|payments?|pay|pay-?bills?|bill-?pay(?:ments?)?|bills?(?:-payments?)?|move-?money|money-?transfers?|send-?money|sendmoney|money|interac|wires?)(?:\.[a-z]+)?(?=[\/?#]|$)|\/(?!TransferInFromNorthStarServlet)[^\/?#]*(?:transfer|payment|billpay)[^\/?#]*servlet/i;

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
  const attached = new Set<unknown>();
  const attach = async (target: Parameters<ReturnType<Page["context"]>["newCDPSession"]>[0]) => {
    const cdp = await page.context().newCDPSession(target);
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
        // "Aborted" leaves the current page on screen.
        void cdp.send("Fetch.failRequest", { requestId, errorReason: "Aborted" }).catch(() => {});
      } else void cdp.send("Fetch.continueRequest", { requestId }).catch(() => {});
    });
    await cdp.send("Network.enable");
    await cdp.send("Network.setBypassServiceWorker", { bypass: true });
    await cdp.send("Fetch.enable", { patterns: [{ urlPattern: "*", resourceType: "Document", requestStage: "Response" }] });
  };
  await attach(page);
  // A frame from another site can run in its own process, with its own session.
  page.on("framenavigated", (frame) => {
    if (frame === page.mainFrame() || attached.has(frame)) return;
    attached.add(frame);
    void attach(frame).catch(() => attached.delete(frame)); // same process: the tab's session covers it
  });
}
