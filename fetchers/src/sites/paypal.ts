// PayPal: the activity CSV report (Activity download page, /reports/dlog), with
// the page's own date range. The report builds for a while. The
// balance comes from the API (`bin/cashcast api balances paypal`). Sign-in may
// ask for the person's passkey or code in the window.

import { promo, say, Stop, type Site } from "../site.ts";
import { MONEY_PAGES } from "../money-guard.ts";

/** The dates in a text such as "Dec 21, 2026", as YYYY-MM-DD, in order. */
function dates(text: string): string[] {
  return (text.match(/[A-Z][a-z]{2,8} \d{1,2}, \d{4}/g) ?? []).map((d) => {
    const t = new Date(d);
    return `${t.getFullYear()}-${String(t.getMonth() + 1).padStart(2, "0")}-${String(t.getDate()).padStart(2, "0")}`;
  });
}
const days = (from: string, to: string) => (Date.parse(to) - Date.parse(from)) / 86_400_000;
/** The last day of the month before `today`. */
const lastMonthEnd = (today: string) => new Date(Date.parse(`${today.slice(0, 7)}-01`) - 86_400_000).toISOString().slice(0, 10);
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
    const ready = p.getByRole("row").filter({ has: download });
    const top = () => ready.first();
    // Ours only: asked for today, six months long, up to about now or to the end of the
    // last month: "Past 6 months" can be six whole months (2026-12-23). PayPal's list is
    // not always newest first.
    const ours = (row: string) => {
      const [asked, from, to] = dates(row);
      return asked === s.opts.today && !!from && !!to && days(from, to) >= 175 && days(from, to) <= 190 &&
        (days(to, s.opts.today) <= 7 || to === lastMonthEnd(s.opts.today));
    };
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
      return { ours: (await ready.allInnerTexts()).filter(ours), rows: await p.getByRole("row").count() };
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
      // Building can take minutes. The new report is ready when one more row is ours.
      // "Refresh" stays on the page either way (seen 2026-12-21), so it never means
      // "not yet". The engine leaves 15 minutes after the longest sign-in wait: stay under it.
      const end = Date.now() + Math.min(s.opts.waitMs, 600_000);
      const poll = Math.min(10_000, s.opts.stepMs);
      // PayPal can give no second report for the same day and range (seen 2026-12-23):
      // after a minute with no new row, today's finished six-month report is the answer.
      // A new row without a button is still being built: wait for it to the end.
      const patient = Date.now() + Math.min(60_000, s.opts.waitMs / 4);
      let found = -1;
      for (;;) {
        await p.waitForTimeout(Math.min(2000, poll));
        const texts = await ready.allInnerTexts();
        const building = (await p.getByRole("row").count()) > before.rows;
        const settled = Date.now() >= (building ? end : patient);
        // The new one when there is one: an earlier report of today can stand above it.
        const left = [...before.ours];
        const added = texts.findIndex((t) => ours(t) && !(left.includes(t) && left.splice(left.indexOf(t), 1)));
        found = added >= 0 ? added : settled ? texts.findIndex(ours) : -1;
        // The list can move while it is read: the row must still be the same one.
        if (found >= 0 && (await ready.nth(found).innerText().catch(() => "")) === texts[found]) {
          const late = days(dates(texts[found]!)[2]!, s.opts.today);
          if (late > 7) say("paypal", `the report ends ${late} days ago: newer rows are not in it`, false);
          break;
        }
        if (Date.now() >= end) {
          // Days only, never a date or an amount: what the first report is instead.
          const [asked, from, to] = dates(texts[0] ?? "");
          s.notes.push(`${texts.length} finished reports; the first: ${asked && from && to ? `asked ${days(asked, s.opts.today)} days ago, covers ${days(from, to)} days, ended ${days(to, s.opts.today)} days ago` : "dates not read"}`);
          throw new Stop("drift", "download report");
        }
        if (await refresh().isVisible()) {
          await s.click(refresh());
          await p.waitForTimeout(poll - Math.min(2000, poll));
        }
      }
      await s.download("activity", "csv", () => s.click(ready.nth(found).getByRole("button", { name: /^download$/i })));
    });
  },
};
