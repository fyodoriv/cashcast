// Sun Life (the member site at sunnet.sunlife.com): the transaction history
// CSV, built inside the page by connectors/scripts/sunlife-history.js (the same
// script an agent used to run), the plan value, and (monthly) the newest
// statement PDF. An SMS code goes to the person, who types it in the window.

import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { parseCents, promo, say, type Site } from "../site.ts";
import { MONEY_PAGES } from "../money-guard.ts";

// Seen live 2026-12-22: the plan card on the home page shows "Total balance" next to
// the plan's amount. It is read only when exactly one such label is on the page.
const TOTAL_LABEL = /^total balance$/i;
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
  signedIn: (p) => p.getByRole("heading", { name: /^workplace investments$/i }),
  signedInAddress: { host: "www.sunnet.sunlife.com", path: "/client-investment-portfolio" },
  moneyPages: new RegExp(`${MONEY_PAGES.source}|${PLAN_MONEY.source}`, "i"),
  signIn: {
    username: (p) => p.getByLabel(/access id|username/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^sign in$/i }),
  },
  popups: [promo(/survey|feedback|new/i)],
  async run(s) {
    const p = s.page;
    await s.step("read plan value", async () => {
      // The first amount after a known total label; with none, the balance is a
      // named gap and the history still runs: a wrong balance is worse than none.
      const label = p.getByText(TOTAL_LABEL);
      try {
        await label.first().waitFor({ state: "visible", timeout: s.opts.stepMs });
      } catch {
        say("sunlife", "plan value: no total label on the page, not read", false);
        return;
      }
      // Two plans would give two labels: the total cannot be tied to the RRSP.
      if ((await label.count()) !== 1) {
        say("sunlife", "plan value: more than one total label, not read", false);
        return;
      }
      const text = await label.first().evaluate((el, src) => {
        const re = new RegExp(src, "i");
        const money = /\$\s?[\d,]+\.\d{2}/;
        for (let n: Element | null = el; n; n = n.parentElement) {
          const t = (n as HTMLElement).innerText ?? "";
          if (t.length > 300) return "";
          const at = t.search(re);
          const m = t.slice(at < 0 ? 0 : at).match(money);
          if (m) return m[0];
        }
        return "";
      }, TOTAL_LABEL.source.replace(/^\^|\$$/g, ""));
      try {
        s.balance("RRSP", "investment", parseCents(text));
      } catch {
        say("sunlife", "plan value: no amount beside the total label, not read", false);
      }
    });
    await s.step("open transaction history", async () => {
      // Home > the plan's link > Transactions tab > "View transaction history"
      // (a card whose heading takes the click). A direct link shows a maintenance page.
      await s.click(p.getByRole("link", { name: /^registered retirement savings plan\b/i }).first());
      await s.click(p.getByRole("tab", { name: /^transactions$/i }));
      await s.click(p.getByRole("heading", { name: /^view transaction history$/i }));
      await s.see(p.locator("table.transHistActivityDetail"));
    });
    await s.step("build history", async () => {
      const script = await readFile(HISTORY, "utf8");
      await s.download("history", "csv", async () => {
        await p.evaluate(script);
      });
    });
    if (!s.opts.monthly) return;
    await s.step("statement", async () => {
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
        say("sunlife", "statement: no single Statements filter, not fetched", false);
        return;
      }
      await s.click(filter);
      const rows = p.locator("tbody tr").filter({ has: p.locator("td") });
      await s.see(rows.first());
      const links = rows.first().getByRole("link");
      if ((await links.count()) !== 1) {
        say("sunlife", "statement: the newest row has no single link, not fetched", false);
        return;
      }
      // The list is newest first.
      await s.download("statement", "pdf", () => s.click(links));
    });
  },
};
