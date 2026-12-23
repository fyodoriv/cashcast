// Test helpers: synthetic sites served from a temp folder (no internet), a
// run with short timeouts, and synthetic files that hold canary strings.
// No real amount, payee or account appears here.

import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after } from "node:test";
import { deflateRawSync } from "node:zlib";
import { chromium, type Browser } from "playwright-core";
import { runContext, type Options, type Result, type Site } from "../src/site.ts";

export const TODAY = "2026-12-06";

/** Strings that must never leave the inbox and balance files. */
export const CANARIES = ["CANARY-PAYEE", "CANARY-ACCOUNT", "CANARY-PAGE", "CANARY-NAME"];

export type Files = Record<string, string | Buffer>;

const runDirs: string[] = [];
after(async () => {
  await Promise.all(runDirs.map((dir) => rm(dir, { recursive: true, force: true })));
});

export async function serve(files: Files): Promise<string> {
  const dir = await mkdtemp(join(tmpdir(), "cashcast-fx-"));
  for (const [path, body] of Object.entries(files)) {
    const f = join(dir, path);
    await mkdir(dirname(f), { recursive: true });
    await writeFile(f, body);
  }
  return dir;
}

export interface Run {
  result: Result;
  work: string;
  inbox: string;
  balances: string;
  shapes: string;
}

export function options(work: string, fixtures: string, service: string, extra: Partial<Options> = {}): Options {
  return {
    service,
    inbox: join(work, "inbox"),
    balances: join(work, "balances.json"),
    profile: join(work, "profile"),
    today: TODAY,
    headed: false,
    monthly: false,
    fixtures,
    shapeDir: join(work, "shapes"),
    waitMs: 3000,
    stepMs: 3000,
    chrome: process.env.CASHCAST_FETCH_CHROME || undefined,
    ...extra,
  };
}

// One browser per test file, one fresh context per run: a run starts with no cookies, storage or
// tabs, like a new profile, without paying for a Chrome start each time (2026-12-22: the browser
// tests started about a hundred Chromes). Tests of profiles, shutdown or a crash start their own.
let shared: Promise<Browser> | undefined;
function sharedBrowser(opts: Options): Promise<Browser> {
  shared ??= chromium.launch({
    channel: opts.chrome ? undefined : "chrome",
    executablePath: opts.chrome,
    headless: true,
    // Owner rule: Chrome started by code never touches the login keychain.
    args: ["--use-mock-keychain", "--password-store=basic"],
    timeout: 60_000,
  });
  return shared;
}
after(async () => {
  if (shared) await (await shared).close().catch(() => {});
});

/** A fresh context in this file's one browser, for a test that drives `runContext` itself. */
export async function freshContext(chrome = process.env.CASHCAST_FETCH_CHROME || undefined) {
  return (await sharedBrowser({ chrome } as Options)).newContext({ acceptDownloads: true });
}

export async function run(site: Site, files: Files, extra: Partial<Options> = {}): Promise<Run> {
  const fixtures = await serve(files);
  runDirs.push(fixtures);
  const work = await mkdtemp(join(tmpdir(), "cashcast-run-"));
  runDirs.push(work);
  const opts = options(work, fixtures, site.id, extra);
  const result = await runContext(site, opts, async () => (await sharedBrowser(opts)).newContext({ acceptDownloads: true }));
  return { result, work, inbox: opts.inbox, balances: opts.balances, shapes: opts.shapeDir! };
}

export async function ls(dir: string): Promise<string[]> {
  try {
    return (await readdir(dir)).sort();
  } catch {
    return [];
  }
}

export async function balances(path: string): Promise<{ key: string; kind: string; amount: number; signed?: false }[]> {
  return JSON.parse(await readFile(path, "utf8"));
}

/** An HTML page; `script` runs at the end of the body. */
export function html(body: string, script = ""): string {
  return `<!doctype html><html><head><meta charset="utf-8"><title>t</title></head><body>${body}${
    script ? `<script>${script}</script>` : ""
  }</body></html>`;
}

/** A sign-in form whose fields match every site's `signIn` labels. */
export function signInPage(user: string, button: string): string {
  return html(
    `<form><label for="u">${user}</label><input id="u"><label for="p">Password</label><input id="p" type="password"><button type="button">${button}</button></form>`,
  );
}

/** A promotion pop-up that covers the page until declined. */
export function promoDialog(name: string): string {
  return `<div role="dialog" aria-label="${name}" style="position:fixed;inset:0;background:#fff;z-index:9"><p>CANARY-PAGE</p><button type="button" onclick="this.parentElement.remove()">No thanks</button></div>`;
}

/** A labelled field: `<label for>` plus the control, as banks build forms. */
export function field(label: string, control: string, id: string): string {
  return `<label for="${id}">${label}</label>${control.replace(/^<(\w+)/, `<$1 id="${id}"`)}`;
}

/** An accounts table with Account and Balance columns. */
export function accounts(name: string, rows: [string, string][], balanceHead = "Balance"): string {
  return `<table aria-label="${name}"><thead><tr><th>Account</th><th>${balanceHead}</th></tr></thead><tbody>${rows
    .map(([a, b]) => `<tr><td>${a}</td><td>${b}</td></tr>`)
    .join("")}</tbody></table>`;
}

export function qfx(tail: string): string {
  return `OFXHEADER:100\nDATA:OFXSGML\nVERSION:102\n\n<OFX><BANKMSGSRSV1><STMTTRNRS><STMTRS><BANKACCTFROM><ACCTID>000${tail}</BANKACCTFROM><BANKTRANLIST><STMTTRN><TRNAMT>-1.00<NAME>CANARY-PAYEE</STMTTRN></BANKTRANLIST><LEDGERBAL><BALAMT>12.34<DTASOF>20261206</LEDGERBAL></STMTRS></STMTTRNRS></BANKMSGSRSV1></OFX>\n`;
}

export const CSV = "Date,Description,Amount\n2026-12-01,CANARY-PAYEE,-1.00\n";

export const PDF = Buffer.from("%PDF-1.4\n% CANARY-PAYEE\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n", "latin1");

export const HTML_ERROR = "<html><body><h1>Session expired</h1><p>CANARY-PAGE</p></body></html>";

const CRC = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

function crc32(b: Buffer): number {
  let c = 0xffffffff;
  for (const x of b) c = CRC[(c ^ x) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

/** A small ZIP (deflated when `deflate`), like a broker's statements ZIP. */
export function zip(entries: Record<string, string | Buffer>, deflate = true): Buffer {
  const locals: Buffer[] = [];
  const centrals: Buffer[] = [];
  let offset = 0;
  for (const [name, body] of Object.entries(entries)) {
    const data = Buffer.isBuffer(body) ? body : Buffer.from(body);
    const packed = deflate ? deflateRawSync(data) : data;
    const n = Buffer.from(name);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(deflate ? 8 : 0, 8);
    local.writeUInt32LE(crc32(data), 14);
    local.writeUInt32LE(packed.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(n.length, 26);
    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4);
    central.writeUInt16LE(20, 6);
    central.writeUInt16LE(deflate ? 8 : 0, 10);
    central.writeUInt32LE(crc32(data), 16);
    central.writeUInt32LE(packed.length, 20);
    central.writeUInt32LE(data.length, 24);
    central.writeUInt16LE(n.length, 28);
    central.writeUInt32LE(offset, 42);
    locals.push(local, n, packed);
    centrals.push(central, n);
    offset += 30 + n.length + packed.length;
  }
  const dir = Buffer.concat(centrals);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(Object.keys(entries).length, 8);
  end.writeUInt16LE(Object.keys(entries).length, 10);
  end.writeUInt32LE(dir.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, dir, end]);
}

export const XLSX = zip({ "[Content_Types].xml": "<Types/>", "xl/workbook.xml": "<workbook/>" });

export const reveal = (id: string) => `document.getElementById('${id}').hidden=false`;
