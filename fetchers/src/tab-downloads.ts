// Files of one tab in the owner's own Chrome (decision 0022).
//
// Chrome's download settings apply to the whole browser: changing them would
// catch the owner's own downloads too. So we change none (`noDefaults` on the
// attach) and take our files inside our own tab: an attached document is read
// over CDP and the load is dropped, and a `blob:` or `data:` link is read in the
// page. Nothing of ours is written to the owner's download folder.
//
// Lifecycle: listeners, the binding and the init script belong to the tab.

import type { Page } from "playwright-core";
import { onTabSessions } from "./cdp-tab.ts";

export type FileSource = (listener: (bytes: Promise<Buffer>) => void) => () => void;

const BINDING = "__cashcastFile";

/** Reads a `download` link whose file is in the page. The blob itself is kept,
 * so a page's `connect-src` rule or an early `revokeObjectURL` cannot lose it. */
const IN_PAGE = `(() => {
  const blobs = new Map();
  const make = URL.createObjectURL;
  URL.createObjectURL = function (obj) {
    const url = make.call(URL, obj);
    if (obj instanceof Blob) blobs.set(url, obj);
    return url;
  };
  const text = (bytes) => {
    let s = "";
    for (const b of bytes) s += String.fromCharCode(b);
    return btoa(s);
  };
  const take = (a) => {
    if (!a || !a.hasAttribute("download")) return false;
    const href = a.href;
    const blob = blobs.get(href);
    if (blob) {
      blob.arrayBuffer().then((b) => window.${BINDING}(text(new Uint8Array(b))));
      return true;
    }
    const data = /^data:[^,]*?(;base64)?,(.*)$/is.exec(href);
    if (!data) return false;
    const body = data[1] ? atob(data[2]) : decodeURIComponent(data[2]);
    window.${BINDING}(data[1] ? btoa(body) : text(new TextEncoder().encode(body)));
    return true;
  };
  addEventListener("click", (e) => {
    const a = e.target && e.target.closest ? e.target.closest("a[download]") : null;
    if (take(a)) e.preventDefault();
  }, true);
  // A detached link fires no event on the window.
  const click = HTMLAnchorElement.prototype.click;
  HTMLAnchorElement.prototype.click = function () {
    if (!this.isConnected && take(this)) return;
    click.call(this);
  };
  const dispatch = HTMLAnchorElement.prototype.dispatchEvent;
  HTMLAnchorElement.prototype.dispatchEvent = function (e) {
    if (e.type === "click" && !this.isConnected && take(this)) return false;
    return dispatch.call(this, e);
  };
})();`;

export async function captureDownloads(page: Page): Promise<FileSource> {
  const listeners = new Set<(bytes: Promise<Buffer>) => void>();
  const give = (bytes: Promise<Buffer>) => {
    bytes.catch(() => {});
    for (const l of listeners) l(bytes);
  };
  await page.exposeFunction(BINDING, (b64: string) => give(Promise.resolve(Buffer.from(b64, "base64"))));
  await page.addInitScript(IN_PAGE);
  await onTabSessions(page, async (cdp) => {
    cdp.on("Fetch.requestPaused", (e) => {
      const { requestId } = e;
      const header = (name: string) => e.responseHeaders?.find((h) => h.name.toLowerCase() === name)?.value ?? "";
      const file = e.responseStatusCode === 200 &&
        (/^\s*attachment/i.test(header("content-disposition")) || /^application\/octet-stream/i.test(header("content-type")));
      if (!file) return void cdp.send("Fetch.continueRequest", { requestId }).catch(() => {});
      const bytes = cdp.send("Fetch.getResponseBody", { requestId })
        .then((r) => Buffer.from(r.body, r.base64Encoded ? "base64" : "utf8"));
      give(bytes);
      // Dropped once read: Chrome then saves no copy of ours anywhere.
      void bytes.catch(() => {})
        .then(() => cdp.send("Fetch.failRequest", { requestId, errorReason: "Aborted" }))
        .catch(() => {});
    });
    // With no browser-wide overrides, a tab behind others is throttled.
    await cdp.send("Emulation.setFocusEmulationEnabled", { enabled: true }).catch(() => {});
    await cdp.send("Fetch.enable", { patterns: [{ urlPattern: "*", resourceType: "Document", requestStage: "Response" }] });
  });
  return (listener) => {
    listeners.add(listener);
    return () => void listeners.delete(listener);
  };
}
