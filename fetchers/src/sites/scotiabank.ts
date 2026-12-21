// Scotiabank Scotia OnLine: balances from the Accounts page, a QFX per
// account (its links ignore synthetic clicks, so only real mouse input works),
// statements through the page's own statements API, and Smart Investor
// statements that open as PDF blobs. connectors/playbooks/scotiabank.md has
// the same steps by hand.

import { promo, type Site } from "../site.ts";
import { readAccounts } from "./common.ts";

interface Statement {
  key: string;
  documentDate: string;
}

export const scotiabank: Site = {
  id: "scotiabank",
  start: "https://www.scotiaonline.scotiabank.com/",
  signedIn: (p) => p.getByRole("heading", { name: /^accounts$/i }),
  signIn: {
    username: (p) => p.getByLabel(/username or card number/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^sign in$/i }),
  },
  popups: [promo(/offer|special|scene\+|limited time/i)],
  dialogs: [/download/i],
  async run(s) {
    const p = s.page;
    await s.soft("read balances", async () => {
      await readAccounts(s, p.getByRole("table", { name: /banking/i }), "bank", /^account$/i, /^balance$/i);
      await readAccounts(s, p.getByRole("table", { name: /credit cards/i }), "card", /^account$/i, /^balance$/i);
    });
    // Two layouts seen: "Open account ..." links, and (2026-12-21) account links
    // that show the last four digits in brackets.
    const accounts = () => p.getByRole("link", { name: /open account/i })
      .or(p.getByRole("link").filter({ hasText: /\(\s*\d{4}\s*\)/ }));
    const count = await s.step("list accounts", async () => {
      await s.see(accounts());
      return accounts().count();
    });
    const list = p.url();
    for (let i = 0; i < count; i++) {
      // An account with no download is named as a gap; the next one still runs.
      await s.soft(`account ${i + 1}`, async () => {
        // A real click: these links ignore element.click() from page scripts.
        await s.click(accounts().nth(i));
        await s.see(p.getByRole("heading", { name: /^account details$/i }));
        const key = new URL(p.url()).searchParams.get("accountKey") ?? "";
        await s.click(p.getByRole("button", { name: /^download transactions$/i }));
        const dialog = p.getByRole("dialog", { name: /download/i });
        await s.see(dialog);
        await dialog.getByLabel(/quicken|qfx/i).check();
        await s.download(`account-${i + 1}`, "qfx", () => s.click(dialog.getByRole("button", { name: /^download$/i })));
        if (s.opts.monthly && key) {
          const statements = await s.json<Statement[]>(
            `https://secure.scotiabank.com/my-accounts/api/statements?accountKey=${encodeURIComponent(key)}`,
          );
          const newest = [...statements].sort((a, b) => b.documentDate.localeCompare(a.documentDate))[0];
          if (newest) {
            await s.fetch(
              `statement-${i + 1}-${newest.documentDate}`,
              "pdf",
              `https://secure.scotiabank.com/my-accounts/api/statements/${encodeURIComponent(newest.key)}`,
            );
          }
        }
      });
      await s.step(`back to accounts ${i + 1}`, async () => {
        await p.goto(list);
        await s.see(accounts());
      });
    }
    if (!s.opts.monthly) return;
    const plans = await s.step("open smart investor", async () => {
      const links = p.getByRole("link", { name: /smart investor/i });
      return links.count();
    });
    for (let i = 0; i < plans; i++) {
      await s.step(`smart investor statement ${i + 1}`, async () => {
        await s.click(p.getByRole("link", { name: /smart investor/i }).nth(i));
        await s.click(p.getByRole("button", { name: /^more options$/i }));
        await s.click(p.getByRole("menuitem", { name: /^view statements$/i }));
        await s.blobPdf(`smart-investor-${i + 1}`, () =>
          s.click(p.getByRole("link", { name: /statement/i }).first()),
        );
        await s.click(p.getByRole("link", { name: /^accounts$/i }));
      });
    }
  },
};
