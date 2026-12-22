// The adapter's fail-closed cases on one synthetic bank (bank.test): every
// hazard seen on real sites stops the run with a fixed reason, and a stopped
// run leaves the inbox and the balances file untouched.

import assert from "node:assert/strict";
import { readFile, stat } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";
import { promo, type Site } from "../src/site.ts";
import { readAccounts } from "../src/sites/common.ts";
import { accounts, balances, CANARIES, html, HTML_ERROR, ls, PDF, promoDialog, qfx, run, signInPage, zip } from "./helpers.ts";

const H = "bank.test";

function fake(over: Partial<Site> = {}): Site {
  return {
    id: "fake",
    start: `https://${H}/`,
    signedIn: (p) => p.getByRole("heading", { name: /^home$/i }),
    signIn: {
      password: (p) => p.getByLabel(/^password$/i),
      submit: (p) => p.getByRole("button", { name: /^sign in$/i }),
    },
    popups: [promo(/special offer/i)],
    async run(s) {
      const p = s.page;
      await s.step("read balances", () =>
        readAccounts(s, p.getByRole("table", { name: /accounts/i }), "bank", /^account$/i, /^balance$/i),
      );
      await s.step("download", () => s.download("activity", "qfx", () => s.click(p.getByRole("link", { name: /^download$/i }))));
    },
    ...over,
  };
}

const TABLE = accounts("Accounts", [["Chequing CANARY-ACCOUNT 00123-4567", "$1,234.56"]]);

function home(extra = "", link = "Download") {
  return html(`<h1>Home</h1>${TABLE}<a href="/export.qfx">${link}</a>${extra}`);
}

test("happy path: files reach the inbox, balances are saved", async () => {
  const r = await run(fake(), { [`${H}/index.html`]: home(), [`${H}/export.qfx`]: qfx("4567") });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(r.result.files, [{ name: "fake-activity-2026-12-06.qfx", kind: "qfx" }]);
  assert.deepEqual(await ls(r.inbox), ["fake-activity-2026-12-06.qfx"]);
  assert.deepEqual(await balances(r.balances), [{ key: "4567", kind: "bank", amount: 123456 }]);
  assert.equal((await stat(join(r.inbox, "fake-activity-2026-12-06.qfx"))).mode & 0o777, 0o600);
  assert.equal((await stat(r.balances)).mode & 0o777, 0o600);
});

test("a known promotion is declined and the run goes on", async () => {
  const r = await run(fake(), {
    [`${H}/index.html`]: home(promoDialog("Special offer")),
    [`${H}/export.qfx`]: qfx("4567"),
  });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.equal(r.result.files.length, 1);
});

test("an unknown pop-up stops the run; nothing reaches the inbox", async () => {
  const r = await run(fake(), {
    [`${H}/index.html`]: home(promoDialog("Rate your visit")),
    [`${H}/export.qfx`]: qfx("4567"),
  });
  assert.equal(r.result.status, "stopped");
  assert.equal(r.result.reason, "unknown-popup");
  assert.deepEqual(await ls(r.inbox), []);
  await assert.rejects(readFile(r.balances));
});

test("a renamed control is drift at its step", async () => {
  const r = await run(fake(), { [`${H}/index.html`]: home("", "Export"), [`${H}/export.qfx`]: qfx("4567") });
  assert.equal(r.result.status, "stopped");
  assert.equal(r.result.reason, "drift");
  assert.equal(r.result.step, "download");
  assert.deepEqual(await ls(r.inbox), []);
});

test("a balance in another column is drift, not a balance", async () => {
  const moved = accounts("Accounts", [["Chequing 00123-4567", "$1,234.56"]], "Available balance");
  const r = await run(fake(), {
    [`${H}/index.html`]: html(`<h1>Home</h1>${moved}<a href="/export.qfx">Download</a>`),
    [`${H}/export.qfx`]: qfx("4567"),
  });
  assert.equal(r.result.reason, "drift");
  assert.equal(r.result.step, "read balances");
  await assert.rejects(readFile(r.balances));
});

test("a signed-out session waits for the person instead of guessing", async () => {
  const r = await run(fake(), { [`${H}/index.html`]: signInPage("Username", "Sign in") });
  assert.equal(r.result.status, "waiting", JSON.stringify(r.result));
  assert.equal(r.result.reason, "session");
  assert.equal(r.result.step, "sign in");
});

test("an HTML page saved as a QFX is refused", async () => {
  const r = await run(fake(), { [`${H}/index.html`]: home(), [`${H}/export.qfx`]: HTML_ERROR });
  assert.equal(r.result.reason, "wrong-file");
  assert.deepEqual(await ls(r.inbox), []);
  await assert.rejects(readFile(r.balances));
});

test("a statement that opens as a PDF blob is saved", async () => {
  const site = fake({
    async run(s) {
      await s.step("statement", () =>
        s.blobPdf("statement", () => s.click(s.page.getByRole("button", { name: /^view statement$/i }))),
      );
    },
  });
  const bytes = JSON.stringify([...PDF]);
  const r = await run(site, {
    [`${H}/index.html`]: html(
      `<h1>Home</h1><button type="button" id="v">View statement</button>`,
      `document.getElementById("v").onclick = () => {
        const b = new Blob([new Uint8Array(${bytes})], { type: "application/pdf" });
        window.open(URL.createObjectURL(b));
      };`,
    ),
  });
  assert.equal(r.result.status, "ok", JSON.stringify(r.result));
  assert.deepEqual(await ls(r.inbox), ["fake-statement-2026-12-06.pdf"]);
  assert.deepEqual(await readFile(join(r.inbox, "fake-statement-2026-12-06.pdf")), PDF);
});

const TRUSTED_ONLY = html(
  `<h1>Home</h1><a href="/details.html" id="a">Open account</a>`,
  `document.getElementById("a").addEventListener("click", (e) => { if (!e.isTrusted) e.preventDefault(); });`,
);

test("a link that ignores synthetic clicks opens with a real click", async () => {
  const site = fake({
    async run(s) {
      await s.step("open account", async () => {
        await s.click(s.page.getByRole("link", { name: /^open account$/i }));
        await s.see(s.page.getByRole("heading", { name: /^account details$/i }));
      });
    },
  });
  const r = await run(site, { [`${H}/index.html`]: TRUSTED_ONLY, [`${H}/details.html`]: html("<h1>Account details</h1>") });
  assert.equal(r.result.reason, "no-files", JSON.stringify(r.result)); // reached the end; this fake saves nothing
});

test("the same link does not open with a synthetic click (the fixture is real)", async () => {
  const site = fake({
    async run(s) {
      await s.step("open account", async () => {
        await s.page.getByRole("link", { name: /^open account$/i }).dispatchEvent("click");
        await s.see(s.page.getByRole("heading", { name: /^account details$/i }));
      });
    },
  });
  const r = await run(site, { [`${H}/index.html`]: TRUSTED_ONLY, [`${H}/details.html`]: html("<h1>Account details</h1>") });
  assert.equal(r.result.reason, "drift");
});

test("a ZIP with an HTML page posing as a PDF is refused", async () => {
  const site = fake({
    async run(s) {
      await s.step("statements", () =>
        s.download("statements", "zip", () => s.click(s.page.getByRole("link", { name: /^download$/i }))),
      );
    },
  });
  const r2 = await run(site, {
    [`${H}/index.html`]: html(`<h1>Home</h1><a href="/export.zip">Download</a>`),
    [`${H}/export.zip`]: zip({ "a.pdf": PDF, "b.pdf": HTML_ERROR }),
  });
  assert.equal(r2.result.reason, "wrong-file");
  const ok = await run(site, {
    [`${H}/index.html`]: html(`<h1>Home</h1><a href="/export.zip">Download</a>`),
    [`${H}/export.zip`]: zip({ "Stmt 4567-89 Jan.pdf": PDF, "__MACOSX/x.pdf": "junk", "notes.txt": "x" }),
  });
  assert.equal(ok.result.status, "ok", JSON.stringify(ok.result));
  // Named by place: the account digits in the member name never reach the status line.
  assert.deepEqual(await ls(ok.inbox), ["fake-statements-1-2026-12-06.pdf"]);
  assert.doesNotMatch(JSON.stringify(ok.result), /4567/);
});

test("a stop saves a masked page shape with no data in it", async () => {
  const page = html(
    `<h1>Home</h1><h2>Welcome CANARY-NAME</h2><div aria-label="CANARY-NAME TFSA">x</div><label>CANARY-NAME joint <input></label>
     <select><option>CANARY-ACCOUNT</option></select>${TABLE}<button>Pay CANARY-PAYEE</button><p>CANARY-PAGE</p><a href="/x">Export</a>`,
  );
  const r = await run(fake(), { [`${H}/index.html`]: page });
  assert.equal(r.result.reason, "drift");
  const shape = await readFile(join(r.shapes, "fake-2026-12-06-download.txt"), "utf8");
  for (const c of CANARIES) assert.ok(!shape.includes(c), `${c} in shape`);
  assert.ok(!/1,234|4567/.test(shape), "amount or account digits in shape");
  assert.match(shape, /step: download/);
  assert.match(shape, /th "Account"/);
  assert.match(shape, /table aria="Accounts"/);
});

test("an outline waits until the page has settled", async () => {
  const site: Site = {
    id: "late",
    start: "https://bank.test/",
    signedIn: (p) => p.getByRole("heading"),
    popups: [],
    async run(s) {
      await s.page.evaluate(() => { setTimeout(() => document.body.insertAdjacentHTML("beforeend", '<a href="#x">Export</a>'), 800); });
      await s.outline("late step");
    },
  };
  const r = await run(site, { "bank.test/index.html": html("<h1>Home</h1>") });
  assert.match(await readFile(join(r.shapes, "late-2026-12-06-late-step.txt"), "utf8"), /a "Export"/);
});

test("a covered click says which element covers it, masked, also in the outline", async (t) => {
  const said: string[] = [];
  const write = process.stderr.write.bind(process.stderr);
  t.mock.method(process.stderr, "write", (m: string) => (said.push(String(m)), write(m)));
  const r = await run(fake(), {
    [`${H}/index.html`]: home('<div id="x" aria-label="Cancel CANARY-NAME 4567" style="position:fixed;inset:0;background:#fff"></div>'),
  });
  assert.equal(r.result.reason, "unknown-popup", JSON.stringify(r.result));
  assert.match(said.join(""), /covered by div "Cancel aaaaaa-aaaa 9999"/);
  const shape = await readFile(join(r.shapes, "fake-2026-12-06-download.txt"), "utf8");
  assert.match(shape, /covered by: div "Cancel aaaaaa-aaaa 9999"/);
});

test("the outline marks what is not visible", async () => {
  const r = await run(fake(), {
    [`${H}/index.html`]: html(`<h1>Home</h1><div role="alertdialog" aria-label="Cancel" style="display:none"><button>Close</button></div><a href="#">Export</a><x-wrap style="display:contents"><a href="#">Help</a></x-wrap>`),
  });
  const shape = await readFile(join(r.shapes, "fake-2026-12-06-read-balances.txt"), "utf8");
  assert.match(shape, /div\[role=alertdialog\] \[hidden\]/);
  // A wrapper without a box of its own is not hidden: its content shows.
  assert.match(shape, /^\s*x-wrap$/m);
  assert.match(shape, /^\s*a "Export"$/m);
});
