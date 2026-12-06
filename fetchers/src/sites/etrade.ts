// E*TRADE stock plan (Morgan Stanley at Work): Benefit History and Gains &
// Losses (.xlsx) every run, and (monthly) the statements ZIP, opened here into
// its PDFs. Brokerage rows and balances come from the API
// (`bin/cashcast api download etrade`), not from this script.

import { promo, type Site } from "../site.ts";

export const etrade: Site = {
  id: "etrade",
  start: "https://us.etrade.com/home",
  signedIn: (p) => p.getByRole("heading", { name: /^(stock plan|overview)$/i }),
  signIn: {
    username: (p) => p.getByLabel(/^user id$/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^log on$/i }),
  },
  popups: [promo(/survey|offer|new/i)],
  async run(s) {
    const p = s.page;
    await s.step("benefit history", async () => {
      await s.click(p.getByRole("link", { name: /^my account$/i }));
      await s.click(p.getByRole("link", { name: /^benefit history$/i }));
      await s.download("benefit-history", "xlsx", () => s.click(p.getByRole("button", { name: /^download( expanded)?$/i })));
    });
    await s.step("gains and losses", async () => {
      await s.click(p.getByRole("link", { name: /^gains (&|and) losses$/i }));
      await p.getByLabel(/^tax year$/i).selectOption(s.opts.today.slice(0, 4));
      await s.download("gains-losses", "xlsx", () => s.click(p.getByRole("button", { name: /^download( expanded)?$/i })));
    });
    if (!s.opts.monthly) return;
    await s.step("statements", async () => {
      await p.goto("https://us.etrade.com/etx/pxy/accountdocs#/documents", { timeout: s.opts.stepMs });
      await s.click(p.getByRole("tab", { name: /^statements$/i }));
      await p.getByLabel(/^timeframe$/i).selectOption({ label: "Last 12 Months" });
      await s.click(p.getByRole("button", { name: /^apply$/i }));
      await p.getByLabel(/^select all$/i).check();
      await s.download("statements", "zip", () => s.click(p.getByRole("button", { name: /^download$/i })));
    });
  },
};
