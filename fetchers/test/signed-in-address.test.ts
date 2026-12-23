// A signed-in page without the landmark heading is detected by its parsed address
// (host + path prefix), held for 2 s, with no password or code field. The address
// in a query never counts; a short redirect never counts.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Site } from "../src/site.ts";
import { html, run } from "./helpers.ts";

const H = "www.paypal.com";
const site = (start: string): Site => ({
  id: "paypal",
  start,
  signedIn: (p) => p.getByRole("heading", { name: /^(home|summary)$/i }),
  signedInAddress: { host: H, path: "/myaccount/" },
  popups: [],
  async run() {},
});
const wait = { headed: true, headless: true, waitMs: 5000, stepMs: 3000 } as const;

test("a summary page with no Home or Summary heading is signed in by its address", async () => {
  const r = await run(site(`https://${H}/signin`), {
    [`${H}/signin.html`]: html(`<p>redirecting</p>`, `setTimeout(() => location.replace("/myaccount/summary"), 300)`),
    [`${H}/myaccount/summary.html`]: html(`<p>Hi there</p>`),
  }, wait);
  assert.equal(r.result.reason, "no-files", JSON.stringify(r.result)); // reached the end; this fake saves nothing
});

test("a sign-in page that carries /myaccount/ in its query is not signed in", async () => {
  const r = await run(site(`https://${H}/signin?returnUri=/myaccount/summary`), {
    [`${H}/signin.html`]: html(`<label for=p>Password</label><input id=p type=password>`),
  }, { ...wait, waitMs: 3500 });
  assert.deepEqual([r.result.status, r.result.reason], ["waiting", "session"], JSON.stringify(r.result));
});

test("a code page under /myaccount/ is not signed in", async () => {
  const r = await run(site(`https://${H}/myaccount/verify`), {
    [`${H}/myaccount/verify.html`]: html(`<p>Enter the code</p><input autocomplete="one-time-code">`),
  }, { ...wait, waitMs: 3500 });
  assert.deepEqual([r.result.status, r.result.reason], ["waiting", "session"], JSON.stringify(r.result));
});

test("a short pass through /myaccount/ before a sign-in page is not signed in", async () => {
  const r = await run(site(`https://${H}/myaccount/hop`), {
    [`${H}/myaccount/hop.html`]: html(`<p>hop</p>`, `setTimeout(() => location.replace("/signin"), 600)`),
    [`${H}/signin.html`]: html(`<label for=p>Password</label><input id=p type=password>`),
  }, { ...wait, waitMs: 4500 });
  assert.deepEqual([r.result.status, r.result.reason], ["waiting", "session"], JSON.stringify(r.result));
});

// Seen on TD 2026-12-22: the accounts address stays for over 2 s while the app
// loads, then the bank moves the tab to its sign-in page.
test("a bank that moves back to its sign-in page late is waited for, not stopped", async () => {
  const late: Site = {
    ...site(`https://${H}/myaccount/loading`),
    async run(s) {
      await s.step("read balances", async () => { await s.see(s.page.getByText(/^my rows$/i)); });
    },
  };
  const r = await run(late, {
    [`${H}/myaccount/loading.html`]: html(`<p>loading</p>`, `setTimeout(() => location.replace("/signin"), 3000)`),
    [`${H}/signin.html`]: html(`<label for=p>Password</label><input id=p type=password>`, `setTimeout(() => location.replace("/myaccount/rows"), 5000)`),
    [`${H}/myaccount/rows.html`]: html(`<p>My rows</p>`),
  }, { ...wait, waitMs: 20_000, stepMs: 2500 });
  assert.equal(r.result.reason, "no-files", JSON.stringify(r.result)); // reached the end
});

// Seen on TD 2026-12-22 on a busy Mac: the accounts address was up, but the app had
// drawn nothing for longer than one step may take.
test("an accounts address with an empty page is not signed in yet", async () => {
  const slow: Site = {
    ...site(`https://${H}/myaccount/empty`),
    async run(s) {
      await s.step("read balances", async () => { await s.see(s.page.getByText(/^my rows$/i)); });
    },
  };
  const r = await run(slow, {
    [`${H}/myaccount/empty.html`]: html(`<div id=app></div>`, `setTimeout(() => { document.getElementById("app").innerHTML = "<p>My rows</p>"; }, 7000)`),
  }, { ...wait, waitMs: 20_000, stepMs: 2500 });
  assert.equal(r.result.reason, "no-files", JSON.stringify(r.result)); // reached the end
});

// Only an empty read is a blank page: a page whose text cannot be read is not.
test("an accounts address whose text cannot be read still counts by its address", async () => {
  const r = await run(site(`https://${H}/myaccount/frames`), {
    [`${H}/myaccount/frames.html`]: `<!doctype html><html><frameset><frame src="about:blank"></frameset></html>`,
  }, wait);
  assert.equal(r.result.reason, "no-files", JSON.stringify(r.result));
});

// Seen on PayPal 2026-12-23: a step failed on the reports page, which is not under
// /myaccount/, and the run waited 18 minutes for a sign-in nobody had to do.
test("a stop on a page the script itself opened is a changed page, not a sign-out", async () => {
  const work: Site = {
    ...site(`https://${H}/myaccount/summary`),
    workPaths: ["/reports/"],
    async run(s) {
      await s.step("open report page", async () => { await s.page.goto(`https://${H}/reports/dlog`); });
      await s.step("set date range", async () => { await s.see(s.page.getByText(/^not here$/i)); });
    },
  };
  const r = await run(work, {
    [`${H}/myaccount/summary.html`]: html(`<p>Hi there</p>`),
    [`${H}/reports/dlog.html`]: html(`<p>Reports</p>`),
  }, { ...wait, waitMs: 20_000, stepMs: 1500 });
  assert.deepEqual([r.result.reason, r.result.step], ["drift", "set date range"], JSON.stringify(r.result));
});
