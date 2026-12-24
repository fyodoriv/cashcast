// The one adapter every site script runs through (docs/scripted-downloads-plan.md).
//
// It uses an isolated browser context for one service, signs in (a saved
// session, a 1Password reference, or the person in the window), runs the
// site's named steps, and checks every file before it reaches the inbox.
// What it prints is one JSON status line with counts and fixed words only:
// never an amount, a payee, an account number, page text or a screenshot.
//
// Lifecycle: one Session per service run (one `runContext` call); it
// owns the browser context, a staging folder that is deleted at the end, and
// the balances list, which is written only when the whole run succeeds.

import { execFile } from "node:child_process";
import { rmSync } from "node:fs";
import { chmod, mkdir, mkdtemp, readdir, readFile, rename, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { chromium, type BrowserContext, type Request, type Route, type Locator, type Page } from "playwright-core";
import { guardRedirects, namesMoney } from "./money-guard.ts";
import { captureDownloads, type FileSource } from "./tab-downloads.ts";
import { maskedCover, maskedShape } from "./shape.ts";
import { unzip } from "./unzip.ts";

/** Why a service stopped. A fixed list: the engine refuses any other word. */
export type Reason =
  | "drift"
  | "unknown-popup"
  | "session"
  | "wrong-file"
  | "blocked"
  | "timeout"
  | "no-files"
  | "in-downloads"
  | "money-word"
  | "money-page"
  | "error";

/** Said once for a stop the person must act on. Fixed words: the engine's batch
 * relay passes exactly these on (`relay_line`), with no name, account or address. */
const STOP_SENTENCES: Partial<Record<Reason, string>> = {
  "money-word": "a control that names money was not clicked",
  "money-page": "the tab reached a page that moves money, so this bank was stopped",
  "in-downloads": "a file from this bank may be in your Downloads folder",
};

export type Status = "ok" | "waiting" | "stopped";

export type FileKind = "qfx" | "csv" | "pdf" | "xlsx" | "zip";

export type BalanceKind = "bank" | "card" | "investment" | "crypto";

/** A balance read from a page. `key` is the account's last 4 digits, or a
 * plain name with no digits (TFSA, BTC) for investments. */
export interface Balance {
  key: string;
  kind: BalanceKind;
  /** Cents for money; satoshis for crypto. A card's value is what it owes:
   * positive owed, negative in credit. */
  amount: number;
  /** Written only as `false`: a card whose page shows a size and no sign or
   * word that tells owed from credit. The engine takes the sign from the file. */
  signed?: false;
}

export interface Options {
  service: string;
  inbox: string;
  balances: string;
  profile: string;
  today: string;
  headed: boolean;
  /** Tests only: hide the window of a headed run (it still waits for the person). */
  headless?: boolean;
  /** Monthly run: also fetch statements. */
  monthly: boolean;
  /** Serve every host from this folder instead of the internet (tests). */
  fixtures?: string;
  shapeDir?: string;
  /** The user's `downloads/` folder: each run stages in its own subfolder. */
  stageDir?: string;
  /** The tabs this run opened, for the caller to close on a signal. */
  tabs?: Set<Page>;
  /** Opens the run's tab, so the caller counts it from the first moment. */
  openTab?: () => Promise<Page>;
  /** How long to wait for the person (passkey, 2FA, sign-in). */
  waitMs: number;
  /** How long one step may wait for its landmark. */
  stepMs: number;
  /** How long a signed-in address may stay empty before one reload (tests shorten it). */
  blankReloadMs?: number;
  usernameRef?: string;
  passwordRef?: string;
  /** Chrome to run; default: the installed Google Chrome. */
  chrome?: string;
}

type SessionOptions = Omit<Options, "profile"> & { onWait?: () => void };

export interface Popup {
  /** The pop-up, when it shows. */
  find: (p: Page) => Locator;
  /** Its close or decline button. */
  close: (p: Page) => Locator;
}

export interface SignIn {
  username?: (p: Page) => Locator;
  password: (p: Page) => Locator;
  submit: (p: Page) => Locator;
}

export interface Site {
  id: string;
  start: string;
  /** A signed-in address, opened first in the owner's Chrome only: the bank's
   * session there can still be good, and a sign-in page shows when it is not. */
  home?: string;
  /** Landmark that shows the person is signed in. */
  signedIn: (p: Page) => Locator;
  /** A second way in, for a page without the landmark: the parsed address (exact
   * host, path prefix) of a signed-in page seen on a real run. Counts only while no
   * password or code field shows, and only after it holds for `ADDRESS_HOLD_MS`. */
  signedInAddress?: { host: string; path: string };
  /** Other pages of the same host the script itself opens: a stop there is a changed
   * page, never a sign-out (PayPal's reports page, 2026-12-23). */
  workPaths?: string[];
  /** The bank's own "there was an error" page. It gets one reload of the start
   * page; a second one stops the run at "bank error page". */
  errorPage?: (p: Page) => Locator;
  /** Addresses (path or query) of pages that move money, seen on a real run. The
   * run's own tab never opens one, whoever asks for it: the page or a click. */
  moneyPages?: RegExp;
  /** Absent: the site signs in with a passkey only (the person approves). */
  signIn?: SignIn;
  /** Known pop-ups (promotions, surveys) the adapter closes by itself. */
  popups: Popup[];
  /** Names of dialogs the flow opens on purpose (an export dialog). */
  dialogs?: RegExp[];
  run: (s: Session) => Promise<void>;
}

export interface Result {
  service: string;
  status: Status;
  step: string;
  /** Other steps skipped in the same run, beside `step`. */
  gaps?: string[];
  /** Every step ran to the end; only the named steps were skipped ("ok with gaps"). */
  complete?: true;
  reason?: Reason;
  files: { name: string; kind: FileKind }[];
  balances: number;
}

export class Stop extends Error {
  reason: Reason;
  step: string;
  status: Status;
  constructor(reason: Reason, step: string, status: Status = "stopped") {
    super(`${reason} at ${step}`);
    this.reason = reason;
    this.step = step;
    this.status = status;
  }
}

/** Close buttons that every known promotion uses. */
export const DECLINE = /^(no,? thanks|not now|close|remind me later|maybe later|dismiss|skip)$/i;

/** A standard promotion pop-up: a dialog whose name matches `name`. */
export function promo(name: RegExp): Popup {
  return {
    find: (p) => p.getByRole("dialog", { name }),
    close: (p) => p.getByRole("dialog", { name }).getByRole("button", { name: DECLINE }),
  };
}

/** A word a header row holds when it is the whole file (an export with no rows). */
const HEADER_WORD = /(?<![a-z])(date|time|amount|balance|description|type|report|account|transaction|symbol|units)s?(?![a-z])/i;

/** True when the first line is a header row. An error body sent as a CSV is not:
 * JSON and HTML open with a bracket; prose has no delimiter, ends like a sentence
 * or is followed by a line without it; an error table starts with "error". */
function csvHeader(text: string): boolean {
  if (/^\s*[<{[]/.test(text)) return false;
  const [head = "", ...rest] = text.split(/\r?\n/);
  const delimiter = [",", ";", "\t"].find((d) => head.includes(d));
  if (!delimiter) return false;
  const cells = head.split(delimiter).map((c) => c.trim().replace(/^"|"$/g, ""));
  // A number or a date first means a data row, so there is no header.
  if (/^[\d$-]/.test(cells[0]) || /^error$/i.test(cells[0])) return false;
  if (cells.some((c) => /[.!?]$/.test(c) && c.split(/\s+/).length > 2)) return false;
  // An empty export can end with an "As of ..." footer: that is no data row.
  const next = rest.find((l) => l.trim() && !/^"?as of\b/i.test(l.trim()));
  return next === undefined ? HEADER_WORD.test(head) : next.includes(delimiter);
}

const MAGIC: Record<FileKind, (b: Buffer) => boolean> = {
  qfx: (b) => {
    const head = b.subarray(0, 2048).toString("latin1").toUpperCase();
    return (head.includes("OFXHEADER") || head.includes("<OFX>")) && !head.includes("<HTML");
  },
  csv: (b) => csvHeader(b.subarray(0, 4096).toString("utf8").replace(/^\uFEFF/, "")),
  pdf: (b) => b.subarray(0, 5).toString("latin1") === "%PDF-",
  xlsx: (b) => b.subarray(0, 4).toString("latin1") === "PK\u0003\u0004",
  zip: (b) => b.subarray(0, 4).toString("latin1") === "PK\u0003\u0004",
};

/** True when `bytes` look like a file of `kind` (not an HTML error page). */
export function looksLike(kind: FileKind, bytes: Buffer): boolean {
  return MAGIC[kind](bytes);
}

/** Cents from text such as "$1,234.56", "-$12.00", "12.00 CR" or "(5.00)".
 * Throws when the text holds no amount: a missing figure is drift. */
export function parseCents(text: string): number {
  const t = text.replace(/−/g, "-").replace(/\s+/g, " ").trim();
  const m = t.match(/(-|\()?\s*(?:CA)?\$?\s*(-)?\s*(\d{1,3}(?:,\d{3})*|\d+)\.(\d{2})\s*(\)|CR\b)?/i);
  if (!m) throw new Error("no amount");
  const whole = Number(m[3].replace(/,/g, ""));
  const cents = whole * 100 + Number(m[4]);
  const negative = Boolean(m[1] || m[2] || m[5]);
  return negative ? -cents : cents;
}

/** Satoshis from text such as "0.12345678 BTC". */
export function parseSats(text: string): number {
  const m = text.match(/(\d+)(?:\.(\d{1,8}))?\s*BTC/i);
  if (!m) throw new Error("no BTC amount");
  return Number(m[1]) * 1e8 + Number((m[2] ?? "").padEnd(8, "0"));
}

/** The last 4 digits in a label ("Smart Account 00123-4567" → "4567"). */
export function lastFour(label: string): string {
  const digits = label.replace(/\D/g, "");
  if (digits.length < 4) throw new Error("no account digits");
  return digits.slice(-4);
}

function opRead(ref: string): Promise<string> {
  return new Promise((resolve, reject) => {
    // Only the scoped service account the engine passes (one read-only vault);
    // never the desktop app, which asks for the whole account (decision 0018).
    if (!process.env.OP_SERVICE_ACCOUNT_TOKEN) return reject(new Error("no scoped 1Password token"));
    const env = { ...process.env, OP_BIOMETRIC_UNLOCK_ENABLED: "false" };
    execFile("op", ["read", "--no-newline", ref], { timeout: 120_000, env }, (err, out) => {
      // The error may quote the command line; never pass it on.
      if (err) reject(new Error("1Password read failed"));
      else resolve(out);
    });
  });
}

export function say(service: string, text: string, notify: boolean) {
  process.stderr.write(`cashcast-fetch: ${service}: ${text}\n`);
  if (notify && process.platform === "darwin") {
    execFile(
      "osascript",
      ["-e", `display notification ${JSON.stringify(text)} with title "cashcast"`],
      () => {},
    );
  }
}

const TYPES: Record<string, string> = {
  ".html": "text/html",
  ".json": "application/json",
  ".js": "text/javascript",
};

const ATTACH: Record<string, string> = {
  ".qfx": "application/vnd.intu.qfx",
  ".csv": "text/csv",
  ".pdf": "application/pdf",
  ".xlsx": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
  ".zip": "application/zip",
};

/** The fixture file for a URL: `dir/<host>/<path>` (or with `.html` or
 * `.json` added; `.post` for a POST). Null when there is none. */
async function fixture(dir: string, href: string, method: string) {
  const url = new URL(href);
  let path = url.pathname.endsWith("/") ? `${url.pathname}index.html` : url.pathname;
  if (method === "POST") path = `${path}.post`;
  for (const p of [path, `${path}.html`, `${path}.json`]) {
    let body: Buffer;
    try {
      body = await readFile(join(dir, url.host, p));
    } catch {
      continue;
    }
    const ext = extname(p.replace(/\.post$/, ""));
    const attach = ATTACH[ext] && url.searchParams.get("inline") !== "1";
    const headers: Record<string, string> = attach
      ? { "content-type": ATTACH[ext], "content-disposition": `attachment; filename="download${ext}"` }
      : { "content-type": ATTACH[ext] ?? TYPES[ext] ?? "text/html" };
    return { body, headers };
  }
  return null;
}

/** Serve every request from the fixtures folder and refuse any other: a test
 * run never reaches the internet. A file named `*.qfx|csv|pdf|xlsx|zip` is
 * sent as an attachment (a download); `?inline=1` sends a PDF to show in a tab. */
async function routeFixtures(ctx: BrowserContext | Page, dir: string) {
  await ctx.route("**/*", async (route) => {
    const req = route.request();
    if (/^(data|blob):/.test(req.url())) return route.continue();
    const hit = await fixture(dir, req.url(), req.method());
    if (!hit) return route.abort("blockedbyclient");
    return route.fulfill({ status: 200, body: hit.body, headers: hit.headers });
  });
}

/** Keeps every PDF blob a page makes (`URL.createObjectURL`), for sites that
 * open statements in a blob tab instead of downloading them. */
const BLOB_HOOK = `(() => {
  const keep = (window.__cashcastPdfs = []);
  const make = URL.createObjectURL;
  URL.createObjectURL = function (obj) {
    if (obj instanceof Blob && obj.type === "application/pdf") keep.push(obj);
    return make.call(URL, obj);
  };
})();`;

export class Session {
  /** The address this run opens first. */
  first = "";
  /** How often the money-page guard answered with nothing. */
  moneyBlocked = 0;
  page: Page;
  ctx: BrowserContext;
  opts: SessionOptions;
  site: Site;
  current = "start";
  files: { name: string; kind: FileKind; staged: string }[] = [];
  balances: Balance[] = [];
  stage: string;
  unknownPopup = false;
  /** The pop-up check that is still looking at a dialog; a step waits for its answer. */
  looking: Promise<void> = Promise.resolve();
  /** Fixed sentences about pop-ups, for the outline only: never page text. */
  notes: string[] = [];
  /** What lay over the last click that failed for it (masked). */
  covered = "";
  /** The page is the person's own tab (real Chrome path): never navigate it first. */
  reuse = false;
  /** Steps skipped on a page change. The run still reports them: never a full "ok". */
  gaps: string[] = [];
  /** The first step skipped because a control on it named money. */
  refused?: string;

  /** Where the tab's files arrive. In the owner's Chrome it is replaced by
   * `captureDownloads`, which changes no browser-wide download setting. */
  fileSource: FileSource = {
    on: (listener) => {
      const on = (dl: import("playwright-core").Download) => listener(downloadBytes(dl, this.stage));
      this.page.on("download", on);
      return () => void this.page.off("download", on);
    },
    leaked: () => false,
  };
  /** A move to a money address was seen: nothing else is clicked. */
  moneyReached = false;

  constructor(site: Site, opts: SessionOptions, ctx: BrowserContext, page: Page, stage: string) {
    this.site = site;
    this.opts = opts;
    this.ctx = ctx;
    this.page = page;
    this.stage = stage;
  }

  /** Runs one named step; a timeout or a missing landmark stops the service. */
  async step<T>(name: string, fn: () => Promise<T>): Promise<T> {
    this.current = name;
    // Names come from the script. Never send page text or an exception message.
    if (this.opts.headed) say(this.site.id, `starting ${name}`, false);
    try {
      const out = await fn();
      await this.looking;
      this.checkAddress();
      if (this.unknownPopup) throw new Stop("unknown-popup", name);
      return out;
    } catch (e) {
      await this.looking;
      let stop = this.classify(e);
      // Signed out after something was read: not a changed page. The run stops
      // here; it never waits for, or repeats, a sign-in in the middle of its work.
      if (stop.reason === "drift" && (this.files.length || this.balances.length || this.gaps.length) && (await this.onSignInPage())) {
        say(this.site.id, "the bank signed out during the run", false);
        // "stopped", not "waiting": nobody is asked to sign in, and what was read stays.
        stop = new Stop("session", name);
      }
      if (this.opts.headed) {
        say(this.site.id, `stopped at ${name} (${stop.reason})`, false);
        if (e instanceof Error && e.name === "TimeoutError") {
          // Fixed words and our own locator text only: never the page's text.
          const ms = /Timeout (\d+)ms/.exec(e.message)?.[1] ?? "?";
          const waits = e.message.split("\n").filter((l) => /^\s*- waiting for (getBy|locator\()/.test(l)).slice(0, 2).map((l) => l.trim().slice(0, 160));
          say(this.site.id, `timeout ${ms} ms at ${name}${waits.length ? `: ${waits.join(" | ")}` : ""}`, false);
        } else if (stop.reason === "drift") say(this.site.id, `no timeout at ${name}: the page differs from the script`, false);
      }
      throw stop;
    }
  }

  /** Like `step`, but a page change (drift) skips this step, notes the gap and goes on.
   * Popups, blocks and a closed browser still stop the run. */
  async soft(name: string, fn: () => Promise<void>): Promise<void> {
    try {
      await this.step(name, fn);
    } catch (e) {
      if (!this.skip(name, e)) throw e;
      await this.outline(name).catch(() => {});
      if (this.opts.headed) say(this.site.id, `skipped ${name} (${(e as Stop).reason}); the rest continues`, false);
    }
  }

  /** Notes `name` as a gap when `e` stops that step only, not the bank. */
  skip(name: string, e: unknown): boolean {
    if (!(e instanceof Stop) || (e.reason !== "drift" && e.reason !== "money-word")) return false;
    this.gaps.push(name);
    if (e.reason === "money-word") this.refused ??= name;
    return true;
  }

  classify(e: unknown): Stop {
    // A failed load can throw before the browser shows its error page.
    const failedLoad = e instanceof Error && /net::ERR_(?!ABORTED)/.test(e.message);
    if (failedLoad || onNetworkError(this.page)) return new Stop("blocked", UNREACHABLE);
    if (e instanceof Stop) return e;
    if (this.unknownPopup) return new Stop("unknown-popup", this.current);
    const msg = e instanceof Error ? e.message : "";
    if (/intercepts pointer events/.test(msg)) return new Stop("unknown-popup", this.current);
    if (e instanceof Error && e.name === "TimeoutError") return new Stop("drift", this.current);
    if (/Target (page|closed)|browser has been closed/i.test(msg)) {
      return new Stop("blocked", this.current);
    }
    return new Stop("error", this.current);
  }

  /** Waits for a landmark; returns it. */
  async see(locator: Locator, timeout = this.opts.stepMs): Promise<Locator> {
    const first = locator.first();
    await first.waitFor({ state: "visible", timeout });
    return first;
  }

  /** A real mouse click (a trusted event) on a landmark. */
  async click(locator: Locator, timeout = this.opts.stepMs) {
    const el = await this.see(locator, timeout);
    await this.allow(el);
    this.covered = "";
    try {
      await el.click({ timeout });
    } catch (e) {
      // Say what lies over it, so the next fix does not have to guess.
      if (e instanceof Error && /intercepts pointer events/.test(e.message)) {
        this.covered = await maskedCover(el);
        if (this.covered) say(this.site.id, `covered by ${this.covered}`, false);
      }
      throw e;
    }
    // A move inside one page reports a moment after the click.
    if (this.site.moneyPages) await this.page.evaluate(() => 0).catch(() => {});
    this.checkAddress();
  }

  /** One money address let through the guard once (`onePass`): the page it must
   * be asked from, the address, and, once used, the exact address let through. */
  private pass?: { from: RegExp; to: RegExp };
  passed?: string;
  /** True once the run's one pass has let an address through: there is no other. */
  passSpent = false;

  /** Runs `fn` with one pass armed: the run's own top page, showing an address
   * `from` matches, may load one address `to` matches, once. Every other money
   * address stays blocked. An unused pass ends with `fn`, also on an error. The
   * address let through stays accepted until the tab leaves it. */
  async onePass<T>(from: RegExp, to: RegExp, fn: () => Promise<T>): Promise<T> {
    if (this.passSpent) throw new Stop("drift", this.current);
    this.pass = { from, to };
    try {
      return await fn();
    } finally {
      this.disarm();
    }
  }

  /** Drops a pass that is still unused. */
  disarm() {
    this.pass = undefined;
  }

  /** True when `request` is the armed pass: it is then spent. */
  admit(request: Request): boolean {
    const pass = this.pass;
    if (!pass || request.frame() !== this.page.mainFrame()) return false;
    if (!pass.from.test(this.page.url()) || !pass.to.test(request.url())) return false;
    this.pass = undefined;
    this.passSpent = true;
    this.passed = request.url();
    return true;
  }

  /** Saves a masked outline of the page and its frames (no values) for the
   * next fix, one file per step. Clicks nothing. */
  async outline(step: string) {
    const dir = this.opts.shapeDir;
    if (!dir) return;
    await mkdir(dir, { recursive: true, mode: 0o700 });
    // A page can finish drawing after it loads: wait, within a few seconds,
    // until two reads agree.
    await this.page.waitForLoadState("networkidle", { timeout: 3000 }).catch(() => {});
    let shape = "";
    const end = Date.now() + 6000;
    for (;;) {
      const next = await maskedShape(this.page).catch(() => "");
      const same = next === shape;
      shape = next || shape;
      if (same || Date.now() >= end) break;
      await new Promise((r) => setTimeout(r, 1500));
    }
    if (!shape) return;
    let at = "?";
    try {
      const u = new URL(this.page.url());
      at = `${u.host}${u.pathname.split("/").map((p) => (PATH_WORDS.has(p.toLowerCase()) ? p : "*")).join("/")}`;
    } catch {
      // Not an address: say nothing about it.
    }
    await writeFile(join(dir, `${this.site.id}-${this.opts.today}-${step.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "")}.txt`), `step: ${step}\naddress: ${at}\n${this.covered ? `covered by: ${this.covered}\n` : ""}${this.notes.map((n) => `note: ${n}\n`).join("")}${shape}`, { mode: 0o600 });
  }

  /** True when a step timed out with nothing read or saved yet, because the tab
   * is no longer at the site's signed-in address. */
  async signedOutAtStart(e: unknown): Promise<boolean> {
    if (!this.site.signedInAddress || this.files.length || this.balances.length || this.gaps.length) return false;
    if (this.classify(e).reason !== "drift" || onSignedInAddress(this.page, this.site)) return false;
    const { signedInAddress: rule, workPaths = [] } = this.site;
    if (workPaths.some((path) => onSignedInAddress(this.page, { ...this.site, signedInAddress: { ...rule, path } }))) return false;
    return !(await this.site.signedIn(this.page).first().isVisible().catch(() => false));
  }

  /** True only when the tab clearly shows a sign-in page: no signed-in landmark,
   * and a password field or the site's own sign-in address. */
  async onSignInPage(): Promise<boolean> {
    if (await this.site.signedIn(this.page).first().isVisible().catch(() => false)) return false;
    if (await this.page.locator("input[type=password]").filter({ visible: true }).first().isVisible().catch(() => false)) return true;
    try {
      const at = new URL(this.page.url());
      const start = new URL(this.site.start);
      // A start address with no path, or one the signed-in app sits at, says nothing.
      return !onSignedInAddress(this.page, this.site) && start.pathname !== "/" && at.host === start.host && at.pathname === start.pathname;
    } catch {
      return false;
    }
  }

  /** Stops the bank once its tab is at a money address, however it got there. */
  checkAddress() {
    const money = this.site.moneyPages;
    if (money && (this.moneyReached || (money.test(this.page.url()) && this.page.url() !== this.passed))) {
      this.moneyReached = true;
      throw new Stop("money-page", "money page");
    }
  }

  /** Refuses a control whose text, label or address names money. */
  async allow(el: Locator) {
    const money = this.site.moneyPages;
    if (!money) return;
    this.checkAddress();
    const facts = await el.evaluate((node) => {
      const e = node as HTMLElement;
      return {
        text: e.innerText || (e as HTMLInputElement).value || "",
        label: `${e.getAttribute("aria-label") ?? ""} ${e.title}`,
        href: e.closest("a[href]")?.getAttribute("href") ?? "",
      };
    }, undefined, { timeout: this.opts.stepMs });
    if (!namesMoney(facts, money, this.page.url())) return;
    throw new Stop("money-word", this.current);
  }

  /** Clicks `trigger` and saves the download it starts as `name`. */
  async download(name: string, kind: FileKind, trigger: () => Promise<void>) {
    await this.downloads([name], kind, trigger);
  }

  /** Collects every download `trigger` starts until `names.length` arrived.
   * A failed or cancelled download stops the step; the listener is removed.
   * `settle.name` names a file from its own bytes (and its place), before it is saved. */
  async downloads(
    names: string[],
    kind: FileKind,
    trigger: () => Promise<void>,
    settle?: { settleMs: number; name?: (bytes: Buffer, i: number) => string },
  ): Promise<number> {
    const got: Buffer[] = [];
    let stop: (() => void) | undefined;
    let timer: NodeJS.Timeout | undefined;
    let quiet: NodeJS.Timeout | undefined;
    const done = new Promise<void>((resolve, reject) => {
      timer = setTimeout(() => {
        if (settle && got.length) resolve();
        else reject(Object.assign(new Error("downloads"), { name: "TimeoutError" }));
      }, this.opts.stepMs);
      stop = this.fileSource.on((file) => {
        file
          .then((bytes) => {
            got.push(bytes);
            if (got.length === names.length) resolve();
            // `settle`: the page's own count can differ from the files it gives. Done
            // when no new file came for `settleMs`; the caller names a shortfall.
            else if (settle) {
              clearTimeout(quiet);
              quiet = setTimeout(resolve, settle.settleMs);
            }
          })
          .catch(() => reject(new Stop("blocked", this.current)));
      });
    });
    done.catch(() => {});
    try {
      await trigger();
      await done;
    } finally {
      clearTimeout(timer);
      clearTimeout(quiet);
      stop?.();
    }
    for (const [i, bytes] of got.entries()) await this.save(settle?.name?.(bytes, i) ?? names[i], kind, bytes);
    return got.length;
  }

  /** A request through the browser's own signed-in session (same cookies).
   * Playwright does not route these requests, so a test run reads the same
   * fixtures folder directly: no request leaves the computer in a test. */
  async request(url: string, form?: Record<string, string>): Promise<Buffer> {
    if (this.opts.fixtures) {
      const hit = await fixture(this.opts.fixtures, url, form ? "POST" : "GET");
      if (!hit) throw new Stop("drift", this.current);
      return hit.body;
    }
    const res = form
      ? await this.page.request.post(url, { form, timeout: this.opts.stepMs })
      : await this.page.request.get(url, { timeout: this.opts.stepMs });
    if (!res.ok()) throw new Stop("drift", this.current);
    return res.body();
  }

  /** Gets a file through the page's own signed-in session. */
  async fetch(name: string, kind: FileKind, url: string, form?: Record<string, string>) {
    await this.save(name, kind, await this.request(url, form));
  }

  /** JSON from the page's own API. */
  async json<T>(url: string): Promise<T> {
    const body = await this.request(url);
    try {
      return JSON.parse(body.toString("utf8")) as T;
    } catch {
      throw new Stop("drift", this.current);
    }
  }

  /** Clicks `trigger` and saves the PDF the page opens as a blob. */
  async blobPdf(name: string, trigger: () => Promise<void>) {
    const before = await this.page.evaluate(() => (window as any).__cashcastPdfs?.length ?? 0);
    await trigger();
    await this.page.waitForFunction((n) => ((window as any).__cashcastPdfs?.length ?? 0) > n, before, {
      timeout: this.opts.stepMs,
    });
    const b64: string = await this.page.evaluate(async () => {
      const blob: Blob = (window as any).__cashcastPdfs.at(-1);
      const bytes = new Uint8Array(await blob.arrayBuffer());
      let s = "";
      for (const b of bytes) s += String.fromCharCode(b);
      return btoa(s);
    });
    await this.save(name, "pdf", Buffer.from(b64, "base64"));
  }

  /** Checks a file and stages it; files reach the inbox only if the run succeeds.
   * A zip is opened here and each file inside is checked as its own kind. */
  async save(name: string, kind: FileKind, bytes: Buffer) {
    if (!looksLike(kind, bytes)) throw new Stop("wrong-file", this.current);
    if (kind === "zip") {
      // Files inside are named by their place, never by their own name, which
      // can hold an account number; the status line lists file names.
      let n = 0;
      for (const f of unzip(bytes)) {
        const ext = extname(f.name).slice(1).toLowerCase();
        const inner = (ext === "ofx" ? "qfx" : ext) as FileKind;
        if (!(inner in MAGIC) || inner === "zip") continue;
        n += 1;
        await this.save(`${name}-${n}`, inner, f.data);
      }
      return;
    }
    const safe = name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
    const file = `${this.site.id}-${safe}-${this.opts.today}.${kind}`;
    if (this.files.some((f) => f.name === file)) throw new Stop("error", this.current);
    const staged = join(this.stage, file);
    await writeFile(staged, bytes, { mode: 0o600 });
    this.files.push({ name: file, kind, staged });
  }

  /** Notes a balance read from the page. `signed` is false for a card whose
   * page does not say owed or credit: pass its size only (never guess owed). */
  balance(key: string, kind: BalanceKind, amount: number, signed = true) {
    if (kind === "investment" || kind === "crypto") {
      if (/\d{4}/.test(key)) throw new Stop("error", this.current);
    } else if (!/^\d{4}$/.test(key)) {
      throw new Stop("drift", this.current);
    }
    this.balances.push(signed ? { key, kind, amount } : { key, kind, amount: Math.abs(amount), signed: false });
  }

  /** Reads a table's rows by its column headers: the label column and the
   * balance column must both be found by name, so a balance moved to another
   * column (for example "Available credit") stops the run instead of being
   * read as the balance. */
  async table(table: Locator, label: RegExp, amount: RegExp): Promise<{ label: string; amount: string }[]> {
    const t = await this.see(table);
    const heads = await t.locator("thead th, thead td").allInnerTexts();
    const li = heads.findIndex((h) => label.test(h.trim()));
    const ai = heads.findIndex((h) => amount.test(h.trim()));
    if (li < 0 || ai < 0) throw new Stop("drift", this.current);
    const rows = await t.locator("tbody tr").all();
    const out: { label: string; amount: string }[] = [];
    for (const r of rows) {
      const cells = await r.locator("th, td").allInnerTexts();
      if (cells.length <= Math.max(li, ai)) continue;
      out.push({ label: cells[li], amount: cells[ai] });
    }
    if (out.length === 0) throw new Stop("drift", this.current);
    return out;
  }
}

/** Closes a tab, but does not wait for one that never answers (PayPal, 2026-12-23):
 * it would hold back the result of the whole run. */
export async function closeSoon(tab: { close(): Promise<void> }, ms = 5000): Promise<void> {
  let timer: NodeJS.Timeout | undefined;
  await Promise.race([tab.close().catch(() => {}), new Promise((r) => { timer = setTimeout(r, ms); })]);
  clearTimeout(timer);
}

/** The person can see it: drawn, inside the window and not fully faded. Playwright's
 * "visible" also counts a closed panel parked off screen (Sun Life, 2026-12-23). */
async function inView(l: Locator): Promise<boolean> {
  if (!(await l.isVisible().catch(() => false))) return false;
  return l.evaluate((el) => {
    const r = el.getBoundingClientRect();
    if (r.bottom <= 0 || r.right <= 0 || r.top >= innerHeight || r.left >= innerWidth) return false;
    for (let n: Element | null = el; n; n = n.parentElement) if (Number(getComputedStyle(n).opacity) === 0) return false;
    return true;
  }, undefined, { timeout: 1000 }).catch(() => false);
}

async function watchPopups(s: Session) {
  const { page, site } = s;
  // A step waits for every check that is still running before it says how it went.
  const watch = (look: () => Promise<void>) => () => {
    const one = look().catch(() => {});
    s.looking = Promise.all([s.looking, one]).then(() => {});
    return one;
  };
  for (const p of site.popups) {
    await page.addLocatorHandler(p.find(page), watch(async () => {
      // A known pop-up whose close button moved is an unknown pop-up now:
      // stop the run, and never let the click fail after the browser closed.
      // A panel parked off screen or fully faded covers nothing: leave it alone.
      const box = p.find(page).first();
      if (!(await inView(box))) return;
      // It can draw before its buttons work, and it can fade out: press again before
      // calling it stuck (Sun Life, 2026-12-23), and Escape as the last try.
      const tries = 4;
      for (let t = 1; t <= tries; t++) {
        const pressed = t === tries
          ? await page.keyboard.press("Escape").then(() => "Escape", () => "Escape failed")
          : await p.close(page).first().click({ timeout: Math.min(s.opts.stepMs, 5000) }).then(() => "Close pressed",
            (e) => (/intercepts pointer/.test(String(e)) ? "Close is covered" : /outside of the viewport/.test(String(e)) ? "Close is outside the view" : "no Close to press"));
        for (let i = 0; i < 20 && (await inView(box)); i++) await page.waitForTimeout(100).catch(() => {});
        const gone = !(await inView(box));
        s.notes.push(`known pop-up, try ${t}: ${pressed}, ${gone ? "gone" : "still there"}`);
        if (gone) return;
      }
      s.unknownPopup = true;
    }), { noWaitAfter: true });
  }
  // Any other dialog that shows over the flow is a pop-up nobody listed:
  // stop instead of guessing which button to press.
  const known = site.dialogs ?? [];
  const dialogs = page.getByRole("dialog").or(page.getByRole("alertdialog"));
  await page.addLocatorHandler(
    // The first one only triggers: two open dialogs must not break the watcher.
    dialogs.first(),
    watch(async () => {
      // The run can end, and the browser close, while this looks at a dialog
      // that has just drawn: that is not a failure of the run.
      const list = await dialogs.all().catch(() => []);
      for (const d of list) {
        if (!(await inView(d))) continue;
        const name = (await d.getAttribute("aria-label").catch(() => null)) ?? (await d.innerText().catch(() => ""));
        if (known.some((k) => k.test(name))) continue;
        for (const p of site.popups) {
          if (await inView(p.find(page).first())) return;
        }
        // A page can show its hidden panels for a moment, before its styles load
        // (Sun Life, 2026-12-23). Only one that stays is a pop-up.
        for (let i = 0; i < 30 && (await inView(d)); i++) await page.waitForTimeout(100).catch(() => {});
        const stays = await inView(d);
        s.notes.push(`a dialog this script does not list: ${stays ? "stays in view" : "only flashed"}`);
        if (stays) {
          s.unknownPopup = true;
          return;
        }
      }
    }),
    { noWaitAfter: true },
  );
}

async function signIn(s: Session) {
  const { page, site, opts } = s;
  // A tab the person already used is left where it is: loading the start page
  // again can end the bank's session.
  if (!s.reuse) {
    await s.step("open sign-in", async () => {
      await page.goto(s.first, { timeout: opts.stepMs });
    });
  }
  const form = site.signIn;
  const state = await s.step("sign in", async () => {
    let either = form ? site.signedIn(page).or(form.password(page)) : site.signedIn(page);
    // The bank's own error page can sit where the sign-in page should be (seen in a tab
    // opened earlier): open the start address once more, as the wait for a sign-in does.
    if (site.errorPage) {
      const broken = site.errorPage(page);
      either = either.or(broken);
      if (!onSignedInAddress(page, site)) {
        await either.first().waitFor({ state: "visible", timeout: opts.stepMs }).catch(() => {});
        if (await broken.first().isVisible().catch(() => false)) {
          say(site.id, "the bank's own error page is showing; opening the start address again", false);
          await page.goto(site.start, { timeout: opts.stepMs });
          await either.first().waitFor({ state: "visible", timeout: opts.stepMs }).catch(() => {});
          if (await broken.first().isVisible().catch(() => false)) throw new Stop("error", "bank error page");
        }
      }
    }
    if (!form) {
      // Passkey-only: the person approves in the window.
      return (await site.signedIn(page).first().isVisible()) ? "in" : "person";
    }
    // A page the address rule knows is checked below, not waited on here.
    if (onSignedInAddress(page, site)) return "person";
    try {
      await either.first().waitFor({ state: "visible", timeout: opts.stepMs });
    } catch (e) {
      // A passkey or code prompt instead of the password form: with a window
      // open, that is the person's to finish, not drift.
      if (opts.headed && e instanceof Error && e.name === "TimeoutError") return "person";
      throw e;
    }
    return (await site.signedIn(page).first().isVisible()) ? "in" : "form";
  });
  if (state === "in") return;
  if (state === "form" && form && opts.passwordRef) {
    await s.step("sign in", async () => {
      if (form.username && opts.usernameRef) {
        const user = form.username(page).first();
        if (await user.isVisible()) await user.fill(await opRead(opts.usernameRef).catch(() => { throw new Stop("blocked", "sign in", "waiting"); }));
      }
      let secret = await opRead(opts.passwordRef!).catch(() => {
        throw new Stop("blocked", "sign in", "waiting");
      });
      await form.password(page).first().fill(secret);
      secret = "";
      await s.click(form.submit(page));
    });
  }
  // Anything left (a code, a passkey, the whole sign-in) is the person's.
  let reloaded = false;
  const onErrorPage = async () => {
    if (reloaded) throw new Stop("error", "bank error page");
    reloaded = true;
    say(site.id, "bank error page; loading the start page once more", false);
    await page.goto(s.first, { timeout: opts.stepMs });
  };
  if (await waitSignedIn(page, site, Math.min(opts.stepMs, 4000), onErrorPage, opts.blankReloadMs)) return;
  if (!opts.headed) throw new Stop("session", "sign in", "waiting");
  if (opts.onWait) {
    say(site.id, "finish signing in", false);
    opts.onWait();
  } else say(site.id, `finish signing in to ${site.id} in its window (passkey or code). Waiting up to ${Math.round(opts.waitMs / 60000)} minutes.`, !opts.fixtures);
  if (!(await waitSignedIn(page, site, opts.waitMs, onErrorPage, opts.blankReloadMs))) throw new Stop("session", "sign in", "waiting");
}

export const ADDRESS_HOLD_MS = 2000;
const BLANK_RELOAD_MS = 45_000;

/** Address words an outline may keep; every other path part can name an account. */
const PATH_WORDS = new Set(["", "my-accounts", "accounts", "account", "details", "download", "downloads", "transactions",
  "statements", "activity", "summary", "online", "ui", "ew", "waw", "webui", "acct", "ezw", "servlet", "myaccount", "reports", "dlog", "login", "signin", "auth"]);

const UNREACHABLE = "site not reachable";
/** The browser's own network error page: no sign-in or retry can happen there. */
const onNetworkError = (page?: Page) => page?.url().startsWith("chrome-error:") ?? false;

/** The page's parsed address matches the site's signed-in rule (never the query or text). */
export function onSignedInAddress(page: Page, site: Site): boolean {
  const rule = site.signedInAddress;
  if (!rule) return false;
  try {
    const u = new URL(page.url());
    return u.protocol === "https:" && u.host === rule.host && u.pathname.startsWith(rule.path);
  } catch {
    return false;
  }
}

/** Signed in: the landmark shows, or the address rule holds for ADDRESS_HOLD_MS with
 * no password or code field visible and something drawn: a busy computer can show the
 * address with an empty page for a long time (TD, 2026-12-22). Such a page is loaded
 * again once after `blankReloadMs`. Polls until `timeoutMs`. */
export async function waitSignedIn(
  page: Page,
  site: Site,
  timeoutMs: number,
  onErrorPage?: () => Promise<void>,
  blankReloadMs = BLANK_RELOAD_MS,
): Promise<boolean> {
  const end = Date.now() + timeoutMs;
  let since = 0;
  let blankSince = 0;
  let reloaded = false;
  const fields = page.locator('input[type=password], input[autocomplete="one-time-code"], input[name*="otp" i]');
  for (;;) {
    if (onNetworkError(page)) throw new Stop("blocked", UNREACHABLE);
    if (await site.signedIn(page).first().isVisible().catch(() => false)) return true;
    if (onErrorPage && (await site.errorPage?.(page).first().isVisible().catch(() => false))) await onErrorPage();
    const there = onSignedInAddress(page, site);
    // Only whether there is any text is kept, never the text.
    // A read that fails says nothing: only an empty read is a blank page.
    const blank = there && (await page.locator("body").innerText({ timeout: 1000 }).then((t) => !t.trim(), () => false));
    if (!blank) blankSince = 0;
    else if (!reloaded && Date.now() - (blankSince ||= Date.now()) >= blankReloadMs) {
      reloaded = true;
      await page.reload({ waitUntil: "commit", timeout: 10_000 }).catch(() => {});
    }
    if (there && !(await fields.first().isVisible().catch(() => false))) {
      since ||= Date.now();
      // An empty page holds the answer back; it does not restart the hold.
      if (!blank && Date.now() - since >= ADDRESS_HOLD_MS) return true;
    } else since = 0;
    if (Date.now() >= end) return false;
    await new Promise((r) => setTimeout(r, 250));
  }
}

/** The bytes of a download. A browser that Playwright only attached to (the
 * owner's own Chrome) keeps the file on its side: `path()` fails there, so the
 * file is streamed into this run's staging folder instead. */
async function downloadBytes(dl: import("playwright-core").Download, stage: string): Promise<Buffer> {
  try {
    return await readFile(await dl.path());
  } catch {
    const copy = join(stage, `dl-${Date.now()}-${Math.random().toString(36).slice(2)}`);
    await dl.saveAs(copy);
    await chmod(copy, 0o600);
    return readFile(copy);
  }
}

/** Lets sites in this profile start several downloads at once (an export
 * dialog that saves one CSV per account). Chrome asks the person otherwise,
 * and a script cannot answer. Only this cashcast profile changes. */
export async function allowDownloads(profile: string) {
  const dir = join(profile, "Default");
  const file = join(dir, "Preferences");
  let prefs: any = {};
  try {
    prefs = JSON.parse(await readFile(file, "utf8"));
  } catch {
    await mkdir(dir, { recursive: true, mode: 0o700 });
  }
  prefs.profile ??= {};
  prefs.profile.default_content_setting_values ??= {};
  if (prefs.profile.default_content_setting_values.automatic_downloads === 1) return;
  prefs.profile.default_content_setting_values.automatic_downloads = 1;
  await writeFile(file, JSON.stringify(prefs), { mode: 0o600 });
}

/** Staging folders of this process (module scope). They hold bank files, so
 * each is removed when its run ends, on a signal and on exit. A killed process
 * cannot clean up: the next run does (`sweepStages`). */
const stages = new Set<string>();
const STAGE = "cashcast-fetch-";

function dropStages() {
  for (const dir of stages) rmSync(dir, { recursive: true, force: true });
}

function watchExit() {
  process.on("exit", dropStages);
  for (const signal of ["SIGINT", "SIGTERM"] as const) {
    process.once(signal, () => {
      dropStages();
      // With no other handler, end as the signal would have.
      if (!process.listenerCount(signal)) process.kill(process.pid, signal);
    });
  }
}

/** Removes folders whose run is gone. A name without a process id (older
 * version) goes once it is an hour old. */
export async function sweepStages(temp = tmpdir()) {
  for (const name of await readdir(temp).catch(() => [])) {
    if (!name.startsWith(STAGE)) continue;
    const dir = join(temp, name);
    const pid = /^(\d+)-/.exec(name.slice(STAGE.length))?.[1];
    if (pid) {
      try {
        process.kill(Number(pid), 0);
        continue;
      } catch (e) {
        if ((e as NodeJS.ErrnoException).code !== "ESRCH") continue;
      }
    } else if (Date.now() - ((await stat(dir).catch(() => undefined))?.mtimeMs ?? Date.now()) < 3_600_000) continue;
    await rm(dir, { recursive: true, force: true }).catch(() => {});
  }
}

let swept: Promise<void> | undefined;

async function openStage(service: string, folder?: string) {
  if (!swept) {
    watchExit();
    swept = sweepStages();
  }
  await swept;
  if (folder) {
    await mkdir(folder, { recursive: true, mode: 0o700 });
    await chmod(folder, 0o700);
    await sweepStages(folder);
  }
  // The name says whose run this is: the process (for the sweep) and the bank.
  const dir = await mkdtemp(join(folder ?? tmpdir(), `${STAGE}${process.pid}-${service}-`));
  stages.add(dir);
  return dir;
}

/** Names every skipped step: `step` holds only the one that decided the result. */
function withGaps(result: Result, s: Session): Result {
  const rest = [...new Set(s.gaps)].filter((g) => g !== result.step);
  if (rest.length) result.gaps = rest;
  return result;
}

/** The last word on a result: a file Chrome saved itself outranks any other
 * cause. Says the fixed sentence of the cause; no name, no account. */
function flag(result: Result, s: Session): Result {
  const out: Result = s.fileSource.leaked() ? { ...result, status: "stopped", reason: "in-downloads", balances: 0 } : result;
  const sentence = out.reason && STOP_SENTENCES[out.reason];
  if (sentence) say(s.site.id, sentence, false);
  return out;
}

/** Runs one site; never throws. The engine reads the returned line. */
export async function runSite(site: Site, opts: Options): Promise<Result> {
  return runContext(site, opts, async () => {
    await mkdir(opts.profile, { recursive: true, mode: 0o700 });
    await chmod(opts.profile, 0o700);
    await allowDownloads(opts.profile);
    return chromium.launchPersistentContext(opts.profile, {
      channel: opts.chrome ? undefined : "chrome",
      executablePath: opts.chrome,
      headless: opts.headless ?? !opts.headed,
      acceptDownloads: true,
      // Owner rule: Chrome started by code never touches the login keychain.
      args: ["--use-mock-keychain", "--password-store=basic"],
      timeout: 60_000,
    });
  });
}

/** Fixture routes and the PDF hook, once per browser context. */
export async function prepareContext(ctx: BrowserContext, fixtures?: string) {
  if (fixtures) await routeFixtures(ctx, fixtures);
  await ctx.addInitScript(BLOB_HOOK);
}

/** The service owns its context and staging directory until this call ends. */
export async function runContext(
  site: Site,
  opts: SessionOptions,
  open: () => Promise<BrowserContext>,
  /** Real Chrome path: the tab the person signed in on. Use it, open none, and leave the window open. */
  existing?: Page,
  /** "tab": the context is the owner's own browser. Fixtures, the blob hook and
   * the close apply to the one new tab this run opens, never to the context,
   * so no other tab of that browser is touched (decision 0022). */
  scope: "context" | "tab" = "context",
): Promise<Result> {
  const result: Result = { service: site.id, status: "ok", step: "start", files: [], balances: 0 };
  let ctx: BrowserContext | undefined;
  let tab: Page | undefined;
  const popups: Page[] = [];
  let stage: string | undefined;
  try {
    stage = await openStage(site.id, opts.stageDir);
    ctx = await open();
    const page = existing ?? (scope === "tab" ? (tab = await (opts.openTab?.() ?? ctx.newPage())) : (ctx.pages()[0] ?? (await ctx.newPage())));
    const own = scope === "tab" ? page : ctx;
    if (!existing) {
      if (opts.fixtures) await routeFixtures(own, opts.fixtures);
      await own.addInitScript(BLOB_HOOK);
    }
    // A second line behind choosing the right button. It covers page loads (top,
    // frame, popup), not background requests: banks load lists with those.
    let session: Session | undefined;
    const money = site.moneyPages;
    const guard = (route: Route) => {
      if (!route.request().isNavigationRequest()) return route.fallback();
      if (session?.admit(route.request())) return route.fallback();
      say(site.id, "blocked a page that moves money", false);
      if (session) {
        session.moneyBlocked++;
        session.notes.push(`${session.current}: a page that moves money was blocked`);
      }
      // An empty 204 answer leaves the current page on screen.
      return route.fulfill({ status: 204 });
    };
    if (money) {
      await own.route(money, guard);
      // Redirect hops never reach `route`. A tab we cannot guard is not used.
      await guardRedirects(page, money, () => {
        say(site.id, "blocked a page that moves money", false);
        if (session) {
        session.moneyBlocked++;
        session.notes.push(`${session.current}: a page that moves money was blocked`);
      }
      });
    }
    opts.tabs?.add(page);
    // Popups our own page opened: guarded, and closed with the run. A popup's
    // first load can precede the guard in the owner's Chrome, so it is closed.
    const onPopup = (popup: Page) => {
      popups.push(popup);
      opts.tabs?.add(popup);
      popup.on("popup", onPopup);
      if (!money) return;
      void popup.route(money, guard).catch(() => {});
      const shut = () => {
        if (money.test(popup.url())) void popup.close().catch(() => {});
      };
      popup.on("framenavigated", shut);
      shut();
    };
    page.on("popup", onPopup);
    if (money) {
      // `#` and history moves make no request: the address itself is checked.
      page.on("framenavigated", (frame) => {
        if (!session) return;
        if (frame === page.mainFrame()) {
          if (frame.url() === session.passed) return;
          // Left: the address let through once is not accepted again.
          session.passed = undefined;
        }
        if (money.test(frame.url())) session.moneyReached = true;
      });
    }
    page.setDefaultTimeout(opts.stepMs);
    const s = new Session(site, opts, ctx, page, stage);
    session = s;
    if (scope === "tab") s.fileSource = await captureDownloads(page);
    s.reuse = !!existing;
    s.first = (scope === "tab" && site.home) || site.start;
    // During manual sign-in the person handles login dialogs. A prompt they
    // already cleared must not mark the following account page as blocked.
    const manual = opts.headed && !opts.passwordRef;
    if (!manual) await watchPopups(s);
    try {
      await signIn(s);
      say(site.id, "signed in", false);
      if (manual) await watchPopups(s);
      // A bank can show its signed-in address while it loads and only then ask
      // for a sign-in (TD, 2026-12-22): wait for the person again, do not stop.
      for (let again = 0; ; again++) {
        try {
          await site.run(s);
          break;
        } catch (e) {
          if (!manual || again >= 3 || !(await s.signedOutAtStart(e))) throw e;
          say(site.id, "the bank asked for a sign-in after all; waiting for it", false);
          opts.onWait?.();
          if (!(await waitSignedIn(page, site, opts.waitMs, undefined, opts.blankReloadMs))) throw new Stop("session", "sign in", "waiting");
          say(site.id, "signed in", false);
        }
      }
      s.checkAddress();
      result.step = "done";
    } catch (e) {
      const stop = s.classify(e);
      result.status = stop.status;
      result.reason = stop.reason;
      result.step = stop.step;
      // Files already saved by earlier steps stay in the inbox and are reported.
      if (s.files.length) await mkdir(opts.inbox, { recursive: true });
      for (const f of s.files) {
        await rename(f.staged, join(opts.inbox, f.name)).catch(async () => {
          await writeFile(join(opts.inbox, f.name), await readFile(f.staged), { mode: 0o600 });
        });
        result.files.push({ name: f.name, kind: f.kind });
      }
      // A bank that signed out during the run: the balances read before it stay.
      if (stop.reason === "session" && stop.step !== "sign in" && s.balances.length) {
        await writeFile(opts.balances, JSON.stringify(s.balances), { mode: 0o600 });
        result.balances = s.balances.length;
      }
      await s.outline(stop.step).catch(() => {});
      return flag(withGaps(result, s), s);
    }
    // Success: move every staged file into the inbox, then the balances.
    await mkdir(opts.inbox, { recursive: true });
    for (const f of s.files) {
      await rename(f.staged, join(opts.inbox, f.name)).catch(async () => {
        await writeFile(join(opts.inbox, f.name), await readFile(f.staged), { mode: 0o600 });
      });
      result.files.push({ name: f.name, kind: f.kind });
    }
    // No balances read and a step skipped: write nothing, so no empty record replaces a real one.
    if (s.balances.length || !s.gaps.length) await writeFile(opts.balances, JSON.stringify(s.balances), { mode: 0o600 });
    result.balances = s.balances.length;
    if (s.gaps.length) {
      // Files and balances are kept, but the run is not "ok": a step was skipped.
      result.status = "stopped";
      result.reason = s.refused ? "money-word" : "drift";
      result.step = s.refused ?? s.gaps[0];
      result.complete = true;
    } else if (!s.files.length) {
      // "ok" always means a file was saved.
      result.status = "stopped";
      result.reason = "no-files";
      result.step = "nothing to download";
    }
    return flag(withGaps(result, s), s);
  } catch {
    result.status = "stopped";
    result.reason = "blocked";
    return result;
  } finally {
    for (const popup of popups) await popup.close().catch(() => {});
    if (existing) {
      // The window stays open; only this run's own tab is closed in owner mode.
    } else if (scope === "tab" && tab) await closeSoon(tab);
    else await ctx?.close().catch(() => {});
    if (stage) {
      await rm(stage, { recursive: true, force: true });
      stages.delete(stage);
    }
  }
}
