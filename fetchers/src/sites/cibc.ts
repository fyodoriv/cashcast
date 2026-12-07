// CIBC Online Banking: balances from My Accounts, one QFX per account from
// the Download transactions form (account, date range, Quicken format).
// connectors/playbooks/cibc.md describes the same steps by hand.

import { promo, type Site } from "../site.ts";
import { daysBefore, readAccounts } from "./common.ts";

export const cibc: Site = {
  id: "cibc",
  start: "https://www.cibconline.cibc.com/",
  signedIn: (p) => p.getByRole("heading", { name: /^my accounts$/i }),
  signIn: {
    username: (p) => p.getByLabel(/card number/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^sign on$/i }),
  },
  // A promotion shows after sign-in (seen 2026-12-06).
  popups: [promo(/offer|special|pre-approved|new for you|limited time/i)],
  async run(s) {
    const p = s.page;
    await s.step("read balances", async () => {
      await readAccounts(s, p.getByRole("table", { name: /bank accounts/i }), "bank", /^account$/i, /^balance$/i);
      await readAccounts(s, p.getByRole("table", { name: /credit cards/i }), "card", /^account$/i, /^balance$/i);
    });
    await s.step("open download form", async () => {
      await s.click(p.getByRole("link", { name: /^download transactions$/i }));
      await s.see(p.getByRole("heading", { name: /^download transactions$/i }));
    });
    const accounts = await s.step("list accounts", async () => {
      const select = await s.see(p.getByLabel(/^account$/i));
      const values = await select.locator("option").evaluateAll((os) =>
        os.map((o) => (o as HTMLOptionElement).value).filter((v) => v !== ""),
      );
      if (values.length === 0) throw Object.assign(new Error("no accounts"), { name: "TimeoutError" });
      return values;
    });
    for (const [i, value] of accounts.entries()) {
      await s.step(`download account ${i + 1}`, async () => {
        await p.getByLabel(/^account$/i).selectOption(value);
        await p.getByLabel(/^from$/i).fill(daysBefore(s.opts.today, 90));
        await p.getByLabel(/^to$/i).fill(s.opts.today);
        await p.getByLabel(/^format$/i).selectOption({ label: "Quicken (QFX)" });
        await s.download(`account-${i + 1}`, "qfx", () => s.click(p.getByRole("button", { name: /^download$/i })));
      });
    }
  },
};
