// Sun Life (the member site at sunnet.sunlife.com): the transaction history
// CSV, built inside the page by connectors/scripts/sunlife-history.js (the same
// script an agent used to run), the plan value, and (monthly) the newest
// statement PDF. An SMS code goes to the person, who types it in the window.

import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { parseCents, promo, Stop, type Site } from "../site.ts";
import { MONEY_PAGES } from "../money-guard.ts";

// The page can come in French (seen in a live run, 2026-12-22), so controls are found by
// structure first; only names proven by a live outline are accepted as words.
// English plan link (seen), French plan link (its masked outline matches letter for letter).
const PLAN_LINK = /^(?:registered retirement savings plan|r[ée]gime enregistr[ée] d['’]épargne-retraite)\b/i;
const MONEY = /^(?:-?\$\s?\d[\d,]*\.\d{2}|-?\d[\d\s\u00a0\u202f]*,\d{2}\s?\$)$/;
// Pages that change investments, move funds, set contributions or withdraw. Own
// list: the plan page shows "Change investments" and the top menu "Put money in"
// (seen 2026-12-22); their addresses were not opened.
const PLAN_MONEY = /change-?investments?|fund-?(?:switch|transfer)|transfer-?funds?|rebalanc|withdraw|put-?money-?in|contribution-?(?:rate|change)|payroll-?contributions?|makeachange/i;
const HISTORY = fileURLToPath(new URL("../../../connectors/scripts/sunlife-history.js", import.meta.url));

export const sunlife: Site = {
  id: "sunlife",
  start: "https://www.sunnet.sunlife.com/signin/mysunlife/home.wca",
  // Seen live 2026-12-22: the start page shows a sign-in form even while the
  // session is good. The signed-in landing page is this one.
  home: "https://www.sunnet.sunlife.com/client-investment-portfolio",
  // The heading is English only. On the French page the address rule signs in (live run r10 passed sign in that way).
  signedIn: (p) => p.getByRole("heading", { name: /^workplace investments$/i }),
  signedInAddress: { host: "www.sunnet.sunlife.com", path: "/client-investment-portfolio" },
  moneyPages: new RegExp(`${MONEY_PAGES.source}|${PLAN_MONEY.source}`, "i"),
  signIn: {
    username: (p) => p.getByLabel(/access id|username/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^sign in$/i }),
  },
  // Plain bold text, not a heading (seen live 2026-12-23). The page shows both languages.
  // The second text is its "Session inactivity" page, after 18 idle minutes (seen the same day).
  errorPage: (p) => p.getByText(/sorry, we cannot process your request|signed out of your session due to/i),
  // The preferences centre closes by its own Close button only.
  popups: [promo(/survey|feedback|new/i), promo(/^manage /i)],
  async run(s) {
    const p = s.page;
    // The plan card holds the plan's link, its amount, then a "Total balance" label
    // and the total (seen 2026-12-22, English; the French page has the same order).
    // Read by structure: climb from the plan link to the first block with amounts
    // and take the second of exactly two. Any other count is a gap.
    await s.soft("read plan value", async () => {
      const link = p.getByRole("link", { name: PLAN_LINK }).first();
      try {
        await link.waitFor({ state: "visible", timeout: s.opts.stepMs });
      } catch {
        throw new Stop("drift", "read plan value");
      }
      const amounts = await link.evaluate((el, src) => {
        const re = new RegExp(src);
        for (let n: Element | null = el.parentElement; n; n = n.parentElement) {
          const found = [...n.querySelectorAll("*")]
            .filter((x) => !x.children.length && re.test(((x as HTMLElement).innerText ?? "").trim()))
            .map((x) => (x as HTMLElement).innerText.trim());
          if (found.length >= 2) return found;
          if (((n as HTMLElement).innerText ?? "").length > 600) return [];
        }
        return [];
      }, MONEY.source);
      if (amounts.length !== 2) throw new Stop("drift", "read plan value");
      // "12 345,67 $" reads as "$12345.67".
      const t = amounts[1]!;
      const text = t.includes(",") && !/\.\d{2}$/.test(t) ? `$${t.replace(/[^\d,-]/g, "").replace(",", ".")}` : t;
      try {
        s.balance("RRSP", "investment", parseCents(text));
      } catch {
        throw new Stop("drift", "read plan value");
      }
    });
    await s.step("open transaction history", async () => {
      // Home > the plan's link > the second tab > the card heading under the tabs
      // (a heading takes the click; there is no link role). A direct link shows a maintenance page.
      await s.click(p.getByRole("link", { name: PLAN_LINK }).first());
      const tabs = p.getByRole("tablist").first().getByRole("tab");
      await s.see(tabs.first());
      // Seen: Overview, Transactions, Investments. Else the English name.
      const tab = (await tabs.count()) === 3 ? tabs.nth(1) : p.getByRole("tab", { name: /^transactions$/i });
      await s.click(tab);
      // After the tabs the visible headings are the panel's title and the history card.
      const cards = p.getByRole("tablist").first().locator("xpath=following::*[@role='heading' or self::h1 or self::h2 or self::h3 or self::h4 or self::h5 or self::h6]");
      const shown = cards.filter({ visible: true });
      await shown.first().waitFor({ state: "visible", timeout: s.opts.stepMs }).catch(() => {});
      const named = p.getByRole("heading", { name: /^view transaction history$/i });
      if (await named.first().isVisible().catch(() => false)) await s.click(named.first());
      else if ((await shown.count()) === 2) await s.click(shown.nth(1));
      else throw new Stop("drift", "open transaction history");
    });
    await s.step("read transaction table", async () => {
      // The title shows before the rows do (live 2026-12-23): allow longer than a step.
      // By class, else by its headers: the same rule as in sunlife-history.js.
      const byHeaders = p.locator("table").filter({ has: p.locator("th", { hasText: /^\s*date\s*$/i }) }).filter({ has: p.locator("th", { hasText: /^\s*plan\s*$/i }) });
      await s.see(p.locator("table.transHistActivityDetail").or(byHeaders), Math.max(s.opts.stepMs, Math.min(60_000, s.opts.stepMs * 4)));
    });
    await s.step("build history", async () => {
      const script = await readFile(HISTORY, "utf8");
      await s.download("history", "csv", async () => {
        await p.evaluate(script);
      });
    });
    if (!s.opts.monthly) return;
    await s.soft("statement", async () => {
      // Home again, then Manage plan > View documents. The "Statements" link narrows
      // the list. Seen live: a row has cells (date, name, type, plan) and no link
      // or button was in the outline, so the PDF control is taken only when the
      // newest row holds exactly one link; else it is a named gap.
      await s.click(p.getByRole("link", { name: /^home$/i }).first());
      await s.click(p.getByRole("button", { name: /^manage plan$/i }));
      await s.click(p.getByRole("link", { name: /^view documents$/i }));
      const filter = p.getByRole("link", { name: /^statements\b/i });
      await s.see(filter.first());
      if ((await filter.count()) !== 1) {
        throw new Stop("drift", "statement");
      }
      await s.click(filter);
      const rows = p.locator("tbody tr").filter({ has: p.locator("td") });
      await s.see(rows.first());
      const links = rows.first().getByRole("link");
      if ((await links.count()) !== 1) {
        throw new Stop("drift", "statement");
      }
      // The list is newest first.
      await s.download("statement", "pdf", () => s.click(links));
    });
  },
};
