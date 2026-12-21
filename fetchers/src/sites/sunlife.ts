// Sun Life (the member site at sunnet.sunlife.com): the transaction history
// CSV, built inside the page by connectors/scripts/sunlife-history.js (the same
// script an agent used to run), the plan value, and (monthly) the newest
// statement PDF. An SMS code goes to the person, who types it in the window.

import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { parseCents, promo, Stop, type Site } from "../site.ts";

// A pop-up is closed only when it has no form field and no button but these.
const SHUT = /^(close|no thanks|not now|dismiss|got it)$/i;
const OTHER_BUTTON = /^(?!(?:close|no thanks|not now|dismiss|got it)$)/i;
const FORM_FIELD = "input, select, textarea, [role=switch], [role=checkbox], [role=radio], [role=combobox], [role=textbox]";
const NOTICE = /survey|feedback|new/i;
// The plan total is read only next to one of these labels.
const TOTAL_LABEL = /\b(?:total investments?|total plan value|plan total|plan value|total account value)\b/i;
const HISTORY = fileURLToPath(new URL("../../../connectors/scripts/sunlife-history.js", import.meta.url));

export const sunlife: Site = {
  id: "sunlife",
  start: "https://www.sunnet.sunlife.com/signin/mysunlife/home.wca",
  signedIn: (p) => p.getByRole("heading", { name: /^my financial centre|^welcome/i }),
  signIn: {
    username: (p) => p.getByLabel(/access id|username/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^sign in$/i }),
  },
  popups: [promo(NOTICE), {
    // Seen 2026-12-20: notices with no usable name. Close one only when its text
    // reads like a survey or notice of news and it holds nothing but plain close
    // buttons. Any other text stops the run (or goes to the local pop-up reader).
    find: (p) => p.getByRole("dialog")
      .filter({ hasText: NOTICE })
      .filter({ has: p.getByRole("button", { name: SHUT }) })
      .filter({ hasNot: p.locator(FORM_FIELD) })
      .filter({ hasNot: p.getByRole("button", { name: OTHER_BUTTON }) })
      .first(),
    close: (p) => p.getByRole("dialog").getByRole("button", { name: SHUT }),
  }],
  async run(s) {
    const p = s.page;
    await s.step("read plan value", async () => {
      // The test id first. Else the first amount after a known total label.
      // With neither, the balance is left out (refused) and the run goes on to
      // the history download: a wrong balance is worse than none.
      const testId = p.getByTestId("plan-total");
      const label = p.getByText(TOTAL_LABEL).or(p.getByRole("group", { name: TOTAL_LABEL }))
        .or(p.getByRole("region", { name: TOTAL_LABEL }));
      try {
        await testId.or(label).first().waitFor({ state: "visible", timeout: s.opts.stepMs });
      } catch {
        return;
      }
      if (await testId.first().isVisible()) {
        try {
          s.balance("RRSP", "investment", parseCents(await testId.first().innerText()));
        } catch {
          throw new Stop("drift", "read plan value");
        }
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
      }, TOTAL_LABEL.source);
      try {
        s.balance("RRSP", "investment", parseCents(text));
      } catch {
        // No amount beside the label: refuse the balance and go on.
      }
    });
    await s.step("open transaction history", async () => {
      await s.click(p.getByRole("link", { name: /^manage plan$/i }));
      await s.click(p.getByRole("link", { name: /^view transaction history$/i }));
      await s.click(p.getByRole("link", { name: /^details$/i }));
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
      await s.click(p.getByRole("link", { name: /^statements$/i }));
      await s.see(p.getByRole("heading", { name: /^statements$/i }));
      // The list is newest first.
      await s.download("statement", "pdf", () => s.click(p.getByRole("link", { name: /^statement for /i }).first()));
    });
  },
};
