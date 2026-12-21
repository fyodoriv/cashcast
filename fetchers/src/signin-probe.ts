// Sign-in window probe: what can a website observe about the Chrome that
// cashcast starts for a person to sign in? No bank is involved. A fixture page
// on 127.0.0.1 records the answers and posts them back; `diffProbes` compares
// two runs. Used to compare (a) the sign-in window with nothing attached, (b)
// the same with Playwright attached, (c) a Chrome started with no flags.
// Nothing here hides or fakes any value: it only reads them.
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";

export type Probe = Record<string, unknown>;

/** Keys whose value changes on every run (time, ports, random ids). They are
 * listed in the report but never counted as a difference. */
export const VOLATILE = new Set(["timing.perfNow", "timing.scriptAt", "timing.readyState", "page.url",
  "storage.quota", "storage.usage", "cookie.seenValue"]);

/** The page script. It runs once, at the top of the page, and again 1.5 s
 * later for things an extension or an injected script adds after load. */
export const PROBE_SCRIPT = String.raw`
(async () => {
  const out = {};
  const set = (k, v) => { out[k] = v; };
  const t0 = performance.now();
  set("timing.scriptAt", Math.round(t0));
  set("timing.readyState", document.readyState);
  set("page.url", location.origin);
  const n = navigator;
  set("nav.webdriver", n.webdriver);
  set("nav.webdriverOwnProperty", Object.prototype.hasOwnProperty.call(n, "webdriver"));
  set("nav.userAgent", n.userAgent);
  set("nav.platform", n.platform);
  set("nav.vendor", n.vendor);
  set("nav.languages", [...(n.languages || [])]);
  set("nav.hardwareConcurrency", n.hardwareConcurrency);
  set("nav.deviceMemory", n.deviceMemory);
  set("nav.maxTouchPoints", n.maxTouchPoints);
  set("nav.pdfViewerEnabled", n.pdfViewerEnabled);
  set("nav.cookieEnabled", n.cookieEnabled);
  set("nav.plugins", [...n.plugins].map(p => p.name).sort());
  set("nav.mimeTypes", n.mimeTypes.length);
  try {
    const u = n.userAgentData;
    set("uach.brands", u ? u.brands.map(b => b.brand + "/" + b.version).sort() : null);
    set("uach.mobile", u ? u.mobile : null);
    if (u) {
      const h = await u.getHighEntropyValues(["architecture", "bitness", "platformVersion", "fullVersionList", "wow64", "model"]);
      set("uach.high", { ...h, fullVersionList: (h.fullVersionList || []).map(b => b.brand + "/" + b.version).sort() });
    }
  } catch (e) { set("uach.error", String(e && e.name)); }
  set("win.outerMinusInnerHeight", outerHeight - innerHeight);
  set("win.outerWidth", outerWidth);
  set("win.screen", [screen.width, screen.height, screen.colorDepth, devicePixelRatio]);
  set("win.chromeObject", typeof window.chrome);
  set("win.chromeKeys", window.chrome ? Object.keys(window.chrome).sort() : null);
  const re = /(^|_)(cdc_|playwright|__pw|selenium|webdriver|puppeteer|nightmare|domAutomation|__driver|callPhantom|_phantom|\$chrome_async|wdc_)/i;
  set("auto.windowProps", Object.getOwnPropertyNames(window).filter(k => re.test(k)).sort());
  set("auto.documentProps", Object.getOwnPropertyNames(document).filter(k => re.test(k)).sort());
  set("auto.documentElementAttrs", [...document.documentElement.getAttributeNames()].sort());
  set("auto.bindings", Object.getOwnPropertyNames(window).filter(k => /^__(playwright|pw|cashcast)/.test(k)).sort());
  const native = f => { try { return /\[native code\]/.test(Function.prototype.toString.call(f)); } catch { return "error"; } };
  set("auto.nativeToString", {
    createObjectURL: native(URL.createObjectURL),
    permissionsQuery: native(n.permissions && n.permissions.query),
    fetch: native(window.fetch),
    webdriverGetter: native(Object.getOwnPropertyDescriptor(Navigator.prototype, "webdriver")?.get),
  });
  // The "Runtime.enable" tell: a console call that serialises an Error runs
  // its stack getter only while a DevTools client has Runtime enabled.
  let leak = false;
  const err = new Error("probe");
  Object.defineProperty(err, "stack", { get() { leak = true; return ""; } });
  console.debug(err);
  await new Promise(r => setTimeout(r, 50));
  set("auto.runtimeEnableLeak", leak);
  try {
    const q = async name => { try { return (await n.permissions.query({ name })).state; } catch (e) { return "error"; } };
    set("perm.notificationsQuery", await q("notifications"));
    set("perm.notificationApi", typeof Notification === "undefined" ? "none" : Notification.permission);
    set("perm.geolocation", await q("geolocation"));
    set("perm.camera", await q("camera"));
    set("perm.microphone", await q("microphone"));
  } catch (e) { set("perm.error", String(e && e.name)); }
  try {
    set("storage.persisted", await n.storage.persisted());
    const est = await n.storage.estimate();
    set("storage.quota", est.quota);
    set("storage.usage", est.usage);
  } catch (e) { set("storage.error", String(e && e.name)); }
  try { localStorage.setItem("probe", "1"); set("storage.localStorage", localStorage.getItem("probe") === "1"); } catch { set("storage.localStorage", false); }
  set("storage.indexedDB", typeof indexedDB !== "undefined");
  set("storage.serviceWorker", "serviceWorker" in n);
  set("cookie.seenValue", document.cookie.split("; ").filter(c => c.startsWith("probe_")).map(c => c.split("=")[0]).sort());
  try {
    const gl = document.createElement("canvas").getContext("webgl");
    const ext = gl && gl.getExtension("WEBGL_debug_renderer_info");
    set("gpu.vendor", ext ? gl.getParameter(ext.UNMASKED_VENDOR_WEBGL) : null);
    set("gpu.renderer", ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : null);
  } catch { set("gpu.error", true); }
  try { set("media.devices", (await n.mediaDevices.enumerateDevices()).length); } catch { set("media.devices", "error"); }
  set("media.voices", (speechSynthesis.getVoices() || []).length);
  set("intl.timeZone", Intl.DateTimeFormat().resolvedOptions().timeZone);
  set("css.prefersColorScheme", matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
  set("timing.perfNow", Math.round(performance.now()));
  await new Promise(r => setTimeout(r, 1500));
  // Anything an extension content script or an injected script added late.
  set("ext.documentElementAttrsLate", [...document.documentElement.getAttributeNames()].sort());
  set("ext.shadowHosts", [...document.querySelectorAll("*")].filter(e => e.shadowRoot).length);
  set("ext.chromeRuntime", !!(window.chrome && window.chrome.runtime));
  const body = JSON.stringify(out);
  await fetch("/result?run=" + encodeURIComponent(new URLSearchParams(location.search).get("run") || ""), { method: "POST", body });
  document.title = "probe-done";
})();
`;

export interface ProbeServer {
  /** http://127.0.0.1:<port>: the probe page lives at `/?run=<name>`. */
  origin: string;
  results: Map<string, Probe>;
  /** Cookie names the browser sent back on a page load, per run name. */
  cookiesSeen: Map<string, string[]>;
  /** Every page load in order, with the probe cookies the browser sent. */
  loads: { run: string; cookies: string[] }[];
  waitFor(run: string, timeoutMs?: number): Promise<Probe>;
  close(): Promise<void>;
}

/** Serves the probe page on 127.0.0.1. Every page load sets one session
 * cookie and one 30-day cookie, and reports which probe cookies came back, so
 * a second Chrome run in the same profile shows whether the cookies survived. */
export async function serveProbe(): Promise<ProbeServer> {
  const results = new Map<string, Probe>();
  const cookiesSeen = new Map<string, string[]>();
  const loads: { run: string; cookies: string[] }[] = [];
  const waiters = new Map<string, ((p: Probe) => void)[]>();
  const server: Server = createServer((req, res) => {
    const url = new URL(req.url ?? "/", "http://127.0.0.1");
    const run = url.searchParams.get("run") ?? "";
    if (req.method === "POST" && url.pathname === "/result") {
      let body = "";
      req.on("data", c => { body += c; });
      req.on("end", () => {
        const probe = JSON.parse(body) as Probe;
        results.set(run, probe);
        for (const w of waiters.get(run) ?? []) w(probe);
        res.statusCode = 204;
        res.end();
      });
      return;
    }
    if (url.pathname !== "/") { res.statusCode = 404; res.end(); return; }
    const sent = (req.headers.cookie ?? "").split("; ").map(c => c.split("=")[0]).filter(n => n.startsWith("probe_")).sort();
    cookiesSeen.set(run, sent);
    loads.push({ run, cookies: sent });
    res.setHeader("set-cookie", [
      "probe_session=s; Path=/; HttpOnly=false",
      `probe_kept=k; Path=/; Max-Age=${30 * 86400}`,
    ]);
    res.setHeader("content-type", "text/html");
    res.end(`<!doctype html><title>probe</title><script>${PROBE_SCRIPT}</script>`);
  });
  await new Promise<void>(r => server.listen(0, "127.0.0.1", r));
  const origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  return {
    origin, results, cookiesSeen, loads,
    waitFor: (run, timeoutMs = 30_000) => new Promise<Probe>((resolve, reject) => {
      const have = results.get(run);
      if (have) return resolve(have);
      const timer = setTimeout(() => reject(new Error(`probe ${run} timed out`)), timeoutMs);
      waiters.set(run, [...(waiters.get(run) ?? []), p => { clearTimeout(timer); resolve(p); }]);
    }),
    close: () => new Promise<void>(r => { server.closeAllConnections?.(); server.close(() => r()); }),
  };
}

/** Keys whose values differ between two probes, volatile keys left out. */
export function diffProbes(a: Probe, b: Probe): { key: string; a: unknown; b: unknown }[] {
  const keys = [...new Set([...Object.keys(a), ...Object.keys(b)])].sort();
  return keys
    .filter(k => !VOLATILE.has(k) && JSON.stringify(a[k]) !== JSON.stringify(b[k]))
    .map(key => ({ key, a: a[key], b: b[key] }));
}
