// Files are read inside our own tab (src/tab-downloads.ts): every way a page
// hands one over, with no browser-wide download setting changed.
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { test } from "node:test";
import { chromium } from "playwright-core";
import { captureDownloads } from "../src/tab-downloads.ts";

// Inline handlers: a bare `URL` would be `document.URL`.
const CASES: Record<string, string> = {
  "attachment link": `<a id="a" href="/file">x</a>`,
  "csv with a download attribute": `<a id="a" download href="/csv">x</a>`,
  "qfx navigation, no disposition": `<a id="a" href="/qfx">x</a>`,
  "unknown type behind a download attribute": `<a id="a" download href="/blobby">x</a>`,
  "download attribute": `<a id="a" download="x.csv" href="/octet">x</a>`,
  "form post": `<form method="post" action="/file"><button id="a">x</button></form>`,
  "data link": `<a id="a" download="x.csv" href="data:text/csv,CANARY">x</a>`,
  "blob link, revoked at once": `<button id="a" onclick="const u = window.URL.createObjectURL(new Blob(['CANARY'])); const a = document.createElement('a'); a.href = u; a.download = 'x'; document.body.append(a); a.click(); window.URL.revokeObjectURL(u)">x</button>`,
  "detached blob click": `<button id="a" onclick="const a = document.createElement('a'); a.href = window.URL.createObjectURL(new Blob(['CANARY'])); a.download = 'x'; a.click()">x</button>`,
  "dispatched click": `<button id="a" onclick="const a = document.createElement('a'); a.href = window.URL.createObjectURL(new Blob(['CANARY'])); a.download = 'x'; a.dispatchEvent(new MouseEvent('click'))">x</button>`,
};

test("each way a page hands over a file reaches the run", async (t) => {
  const server = createServer((req, res) => {
    if (req.url === "/file") return void res.writeHead(200, { "content-type": "text/csv", "content-disposition": "attachment" }).end("CANARY");
    if (req.url === "/octet") return void res.writeHead(200, { "content-type": "application/octet-stream" }).end("CANARY");
    const types: Record<string, string> = { "/csv": "text/csv", "/qfx": "application/vnd.intu.qfx", "/blobby": "application/x-bank", "/missed": "application/x-bank" };
    if (types[req.url!]) return void res.writeHead(200, { "content-type": types[req.url!] }).end("CANARY");
    // A bank page may forbid fetch from the page itself.
    res.writeHead(200, { "content-type": "text/html", "content-security-policy": "connect-src 'none'" });
    res.end(CASES[decodeURIComponent(req.url!.slice(1))] ?? "");
  });
  await new Promise<void>((r) => server.listen(0, "127.0.0.1", r));
  t.after(() => server.close());
  const browser = await chromium.launch({
    channel: process.env.CASHCAST_FETCH_CHROME ? undefined : "chrome",
    executablePath: process.env.CASHCAST_FETCH_CHROME || undefined,
  });
  t.after(() => browser.close());
  const page = await browser.newPage();
  const source = await captureDownloads(page);
  const missed: string[] = [];
  for (const name of Object.keys(CASES)) {
    await page.goto(`http://127.0.0.1:${(server.address() as { port: number }).port}/${encodeURIComponent(name)}`);
    let stop = () => {};
    const got = new Promise<string>((resolve) => {
      stop = source.on((bytes) => void bytes.then((b) => resolve(b.toString())));
      setTimeout(resolve, 3000, "nothing").unref();
    });
    await page.click("#a");
    const text = await got;
    stop();
    if (text !== "CANARY") missed.push(`${name}: ${text}`);
  }
  assert.deepEqual(missed, []);

  // A file Chrome saves by itself is noticed, so the run can say so.
  const base = `http://127.0.0.1:${(server.address() as { port: number }).port}`;
  await page.goto(base);
  assert.equal(source.leaked(), false);
  await page.setContent(`<a id="a" href="${base}/missed">x</a>`);
  await page.click("#a");
  // Wait until the file is noticed (up to 5 s), not a fixed 1.5 s.
  for (let i = 0; i < 100 && !source.leaked(); i++) await page.waitForTimeout(50);
  assert.equal(source.leaked(), true);
});
