// PayPal: the activity CSV report (Activity download page, /reports/dlog), with
// the page's own date range. The report builds for a while. The
// balance comes from the API (`bin/cashcast api balances paypal`). Sign-in may
// ask for the person's passkey or code in the window.

import { promo, Stop, type Site } from "../site.ts";
import { MONEY_PAGES } from "../money-guard.ts";

/** The dates in a text such as "Dec 21, 2026", as YYYY-MM-DD, in order. */
function dates(text: string): string[] {
  return (text.match(/[A-Z][a-z]{2,8} \d{1,2}, \d{4}/g) ?? []).map((d) => {
    const t = new Date(d);
    return `${t.getFullYear()}-${String(t.getMonth() + 1).padStart(2, "0")}-${String(t.getDate()).padStart(2, "0")}`;
  });
}
const days = (from: string, to: string) => (Date.parse(to) - Date.parse(from)) / 86_400_000;
const spanDays = (text: string) => {
  const [from, to] = dates(text);
  return from && to ? days(from, to) : 0;
};

export const paypal: Site = {
  id: "paypal",
  start: "https://www.paypal.com/signin",
  signedIn: (p) => p.getByRole("heading", { name: /^(home|summary)$/i }),
  home: "https://www.paypal.com/myaccount/summary",
  // Seen 2026-12-21 on the owner's signed-in tab: www.paypal.com/myaccount/summary (no Home or Summary heading).
  signedInAddress: { host: "www.paypal.com", path: "/myaccount/" },
  workPaths: ["/reports/"],
  signIn: {
    username: (p) => p.getByLabel(/^email or mobile number$/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^log in$/i }),
  },
  popups: [promo(/offer|new|try/i)],
  // A second line behind choosing the right button.
  moneyPages: MONEY_PAGES,
  async run(s) {
    const p = s.page;
    // Outlined 2026-12-21: the report form and the finished reports share one page.
    const download = p.getByRole("button", { name: /^download$/i });
    const top = () => p.getByRole("row").filter({ has: download }).first();
    const refresh = () => p.getByRole("button", { name: /^refresh$/i }).first();
    // The address alone can count as signed in before the page is ready.
    await s.step("open account home", async () => {
      await s.see(p.getByRole("main").or(p.getByRole("heading")));
    });
    const before = await s.step("open report page", async () => {
      await p.goto("https://www.paypal.com/reports/dlog");
      await s.see(p.getByRole("button", { name: /^create report$/i }));
      // Older reports load after the form: let them arrive before reading the first one.
      await p.waitForLoadState("networkidle", { timeout: s.opts.stepMs }).catch(() => {});
      await top().waitFor({ state: "visible", timeout: Math.min(s.opts.stepMs, 10_000) }).catch(() => {});
      return { top: (await top().isVisible()) ? await top().innerText() : "", count: await download.count(), rows: await p.getByRole("row").count() };
    });
    // The page's default is "Since last download": a short report that would look
    // complete. Ask for six months and read the box back (seen 2026-12-21).
    await s.step("set date range", async () => {
      const box = p.getByLabel(/^date range$/i).first();
      const pick = async (ms: number) => {
        await s.click(box, ms);
        await s.click(p.getByRole("listitem").filter({ hasText: /^\s*past 6 months\s*$/i }), ms);
        const chosen = await box.inputValue();
        return /past 6 months/i.test(chosen) || spanDays(chosen) >= 90;
      };
      // The form can redraw while its reports load and lose the click: load it once more.
      const first = await pick(Math.min(s.opts.stepMs, 10_000)).catch((e) => {
        if (e instanceof Error && e.name === "TimeoutError") return false;
        throw e;
      });
      if (first) return;
      s.notes.push("set date range: the first pick did not hold, the page was loaded again");
      await p.reload();
      await s.see(p.getByRole("button", { name: /^create report$/i }));
      if (!(await pick(s.opts.stepMs))) throw new Stop("drift", s.current);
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
      // The engine leaves 15 minutes after the longest sign-in wait: stay under it.
      const end = Date.now() + Math.min(s.opts.waitMs, 600_000);
      const poll = Math.min(10_000, s.opts.stepMs);
      // PayPal can give no second report for the same day and range (seen 2026-12-23):
      // after a minute with no new row, today's finished six-month report is the answer.
      // A new row without a button is still being built: wait for it to the end.
      const patient = Date.now() + Math.min(60_000, s.opts.waitMs / 4);
      for (;;) {
        await p.waitForTimeout(Math.min(2000, poll));
        const now = (await top().isVisible()) ? await top().innerText() : "";
        // Ours only: a row added or changed, asked for today, covering 90 days or more.
        const [asked, from, to] = dates(now);
        const building = (await p.getByRole("row").count()) > before.rows;
        const settled = Date.now() >= (building ? end : patient);
        const fresh = now !== before.top || (await download.count()) > before.count;
        if ((fresh || settled) && asked === s.opts.today && from && to && days(from, to) >= 90 && days(to, s.opts.today) <= 1) break;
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
