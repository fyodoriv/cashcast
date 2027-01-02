import assert from "node:assert/strict";
import { once } from "node:events";
import { mkdir, readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";

const [base, candidate, output, chrome] = process.argv.slice(2);
assert(base && candidate && output && chrome, "Usage: node actions-proof.mjs BASE HEAD OUTPUT CHROME");
const require = createRequire(resolve(candidate, "fetchers/package.json"));
const { chromium } = require("playwright-core");

async function deploy(root) {
  const web = join(root, "web");
  const fixture = JSON.parse(await readFile(join(web, "src/test/fixture.json"), "utf8"));
  const api = new Map([
    ["/api/users", fixture.users],
    ["/api/plan", fixture.plan],
    ["/api/actions", fixture.actions],
  ]);
  const blocked = [];
  const server = createServer(async (req, res) => {
    const { pathname } = new URL(req.url, "http://127.0.0.1");
    if (req.method !== "GET" || req.headers["x-cashcast-token"]) {
      blocked.push("Non-GET or authenticated request to the fixture server");
      res.writeHead(405).end();
      return;
    }
    if (api.has(pathname)) {
      res.writeHead(200, { "Content-Type": "application/json" }).end(JSON.stringify(api.get(pathname)));
      return;
    }
    if (pathname === "/favicon.ico") {
      res.writeHead(204).end();
      return;
    }
    const asset = /^\/assets\/[\w.-]+\.(js|css)$/.exec(pathname);
    if (pathname !== "/" && !asset) {
      blocked.push("Request outside the fixture and production asset allowlist");
      res.writeHead(404).end();
      return;
    }
    const type = asset ? (asset[1] === "js" ? "text/javascript" : "text/css") : "text/html";
    try {
      const data = await readFile(join(web, "dist", asset ? pathname.slice(1) : "index.html"));
      res.writeHead(200, {
        "Content-Type": type,
        "Content-Security-Policy": "default-src 'self'; style-src 'self' 'unsafe-inline'; form-action 'none'",
      }).end(data);
    } catch {
      blocked.push("Missing production asset");
      res.writeHead(404).end();
    }
  });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  return { server, origin: `http://127.0.0.1:${server.address().port}`, blocked };
}

async function capture(browser, root, isBase) {
  const { server, origin, blocked } = await deploy(root);
  try {
    const context = await browser.newContext({
      viewport: { width: 1100, height: 800 },
      colorScheme: "light",
      serviceWorkers: "block",
    });
    try {
      await context.route("**/*", (route) => {
        const request = route.request();
        if (new URL(request.url()).origin === origin && request.method() === "GET") return route.continue();
        blocked.push("Browser attempted a request outside the deployment or a non-GET request");
        return route.abort();
      });

      const page = await context.newPage();
      page.setDefaultTimeout(10_000);
      await page.goto(`${origin}/#/actions`);
      const card = (name) =>
        page.locator("li.action").filter({ has: page.getByText(name, { exact: true }).and(page.locator("strong")) });
      const sync = card("sync");
      await sync.getByLabel("action", { exact: true }).selectOption("install");
      const runSync = sync.getByRole("button", { name: "Run sync", exact: true });
      if (isBase) {
        await runSync.waitFor({ state: "visible" });
      } else {
        await sync.getByText("bin/cashcast --user NAME sync install", { exact: true }).and(sync.locator("code")).waitFor();
        assert.equal(await runSync.count(), 0, "Run sync should be absent for install");
      }
      const install = await sync.screenshot({ animations: "disabled" });

      const command = isBase ? "bin/cashcast" : "bin/cashcast start";
      const captureTerminalCard = async (name, handoff) => {
        const action = card(name);
        const terminal = action.locator("p").filter({ hasText: "Terminal only:" });
        await terminal.getByText(handoff, { exact: true }).and(terminal.locator("code")).waitFor();
        assert.equal(await action.getByRole("button").count(), 0, `${name} should have no Run control`);
        return action.screenshot({ animations: "disabled" });
      };
      const startup = await captureTerminalCard("start", command);
      const stop = card("stop");
      const summary = stop.locator(":scope > code");
      await summary.and(stop.getByText(command, { exact: true })).waitFor();
      const shutdown = await captureTerminalCard("stop", "bin/cashcast stop");
      return { install, startup, shutdown };
    } finally {
      await context.close();
      assert.deepEqual(blocked, [], "Expected only read requests to the isolated fixture deployment");
    }
  } finally {
    server.close();
  }
}

async function pair(browser, name, before, after, path) {
  const page = await browser.newPage({ viewport: { width: 1600, height: 650 } });
  const image = (bytes, label) =>
    `<section><h2>${label}</h2><img alt="${label}" src="data:image/png;base64,${bytes.toString("base64")}"></section>`;
  try {
    await page.setContent(`
      <style>
        body { margin: 0; background: #f1f4f8; color: #192332; font: 16px system-ui, sans-serif }
        article { padding: 24px }
        h1, h2 { margin: 0 0 12px }
        main { display: grid; grid-template-columns: 1fr 1fr; gap: 16px }
        img { display: block; width: 100%; border: 1px solid #acb4bf }
      </style>
      <article>
        <h1>${name} · Cashcast Actions</h1>
        <main>${image(before, "Before · base")}${image(after, "After · PR head")}</main>
      </article>`);
    await page.locator("article").screenshot({ path });
  } finally {
    await page.close();
  }
}

const browser = await chromium.launch({ executablePath: chrome, headless: true });
try {
  const before = await capture(browser, base, true);
  const after = await capture(browser, candidate, false);
  await mkdir(output, { recursive: true });
  await pair(browser, "Sync install", before.install, after.install, join(output, "sync-install.png"));
  await pair(browser, "Start", before.startup, after.startup, join(output, "start.png"));
  await pair(browser, "Stop", before.shutdown, after.shutdown, join(output, "stop.png"));
  console.log("Sync install: base Run sync visible; head Run sync absent with bin/cashcast --user NAME sync install.");
  console.log("Start: base bin/cashcast; head bin/cashcast start; both terminal-only with no Run control.");
  console.log("Stop: base description names bin/cashcast; head names bin/cashcast start; both say bin/cashcast stop with no Run control.");
  console.log("Three paired screenshots; zero requests outside the read-only fixture deployments.");
} finally {
  await browser.close();
}
