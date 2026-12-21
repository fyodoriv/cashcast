// PayPal: the activity CSV report (Activity download page, /reports/dlog), with
// the page's own date range. The report builds for a while. The
// balance comes from the API (`bin/cashcast api balances paypal`). Sign-in may
// ask for the person's passkey or code in the window.

import { promo, Stop, type Site } from "../site.ts";

export const paypal: Site = {
  id: "paypal",
  start: "https://www.paypal.com/signin",
  signedIn: (p) => p.getByRole("heading", { name: /^(home|summary)$/i }),
  // Seen 2026-12-21 on the owner's signed-in tab: www.paypal.com/myaccount/summary (no Home or Summary heading).
  signedInAddress: { host: "www.paypal.com", path: "/myaccount/" },
  signIn: {
    username: (p) => p.getByLabel(/^email or mobile number$/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^log in$/i }),
  },
  popups: [promo(/offer|new|try/i)],
  async run(s) {
    const p = s.page;
    // Outlined 2026-12-21: the report form and the finished reports share one page.
    const download = p.getByRole("button", { name: /^download$/i });
    const top = () => p.getByRole("row").filter({ has: download }).first();
    const refresh = () => p.getByRole("button", { name: /^refresh$/i }).first();
    const before = await s.step("open report page", async () => {
      await p.goto("https://www.paypal.com/reports/dlog");
      await s.see(p.getByRole("button", { name: /^create report$/i }));
      // Older reports load after the form: let them arrive before reading the first one.
      await p.waitForLoadState("networkidle", { timeout: s.opts.stepMs }).catch(() => {});
      await top().waitFor({ state: "visible", timeout: Math.min(s.opts.stepMs, 10_000) }).catch(() => {});
      return { top: (await top().isVisible()) ? await top().innerText() : "", count: await download.count() };
    });
    await s.step("request report", async () => {
      // The page already offers CSV; set it in case it was changed.
      const format = p.locator("select").filter({ has: p.locator("option", { hasText: /^CSV$/ }) });
      if (await format.count()) await format.first().selectOption({ label: "CSV" }, { force: true });
      await s.click(p.getByRole("button", { name: /^create report$/i }));
    });
    await s.step("download report", async () => {
      // Building can take minutes: wait as for the person. The new report is
      // ready when a row was added or the first row changed. "Refresh" stays on
      // the page either way (seen 2026-12-21), so it never means "not yet".
      const end = Date.now() + s.opts.waitMs;
      const poll = Math.min(10_000, s.opts.stepMs);
      for (;;) {
        await p.waitForTimeout(Math.min(2000, poll));
        const now = (await top().isVisible()) ? await top().innerText() : "";
        if (now && (now !== before.top || (await download.count()) > before.count)) break;
        if (Date.now() >= end) throw new Stop("drift", "download report");
        if (await refresh().isVisible()) {
          await s.click(refresh());
          await p.waitForTimeout(poll - Math.min(2000, poll));
        }
      }
      await s.download("activity", "csv", () => s.click(top().getByRole("button", { name: /^download$/i })));
    });
  },
};
