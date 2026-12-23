// Scotiabank Scotia OnLine: balances from the Accounts page, a QFX per
// account (its links ignore synthetic clicks, so only real mouse input works),
// statements through the page's own statements API, and Smart Investor
// statements that open as PDF blobs. connectors/playbooks/scotiabank.md has
// the same steps by hand.

import type { Locator } from "playwright-core";
import { parseCents, promo, say, Stop, type Session, type Site } from "../site.ts";
import { MONEY_PAGES } from "../money-guard.ts";
import { readAccounts } from "./common.ts";

interface Statement {
  key: string;
  documentDate: string;
}

const INVEST_HOSTS = ["smart-investor-digital.scotiabank.com", "wealthmanagement.scotiabank.com"];
const INVESTMENT = /\/my-accounts\/investment|\/\/wealthmanagement\.scotiabank\.com\//i;

/** Bank and card balances from the account links (seen 2026-12-21). The address
 * gives the kind. Investment rows show two currencies: they are not read. */
async function readRows(s: Session, rows: Locator[]) {
  let read = 0;
  for (const row of rows) {
    const href = (await row.getAttribute("href")) ?? "";
    const kind = /\/my-accounts\/(chequing|savings?)\//i.test(href) ? "bank" : /\/my-accounts\/credit/i.test(href) ? "card" : undefined;
    if (!kind) continue;
    const text = await row.innerText();
    const four = /\(\s*(\d{4})\s*\)/.exec(text)?.[1];
    const amount = (await row.locator("p").allInnerTexts()).map((t) => t.trim()).find((t) => /^[-−]?\s*\$/.test(t));
    if (!four || !amount) throw new Stop("drift", s.current);
    // A card row shows a size; its minus does not say owed or credit (the download does).
    s.balance(four, kind, parseCents(amount), kind !== "card");
    read++;
  }
  if (!read) throw new Stop("drift", s.current);
}

export const scotiabank: Site = {
  id: "scotiabank",
  home: "https://secure.scotiabank.com/my-accounts",
  start: "https://www.scotiaonline.scotiabank.com/",
  signedIn: (p) => p.getByRole("heading", { name: /^accounts$/i }),
  signIn: {
    username: (p) => p.getByLabel(/username or card number/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^sign in$/i }),
  },
  popups: [promo(/offer|special|scene\+|limited time/i)],
  dialogs: [/download/i],
  moneyPages: MONEY_PAGES,
  async run(s) {
    const p = s.page;
    // Two layouts seen: "Open account ..." links, and account links under
    // `/my-accounts/` that show the last four digits in brackets.
    const accounts = () => p.getByRole("link", { name: /^open account\b/i })
      .or(p.locator('a[href*="/my-accounts/"], a[href*="wealthmanagement.scotiabank.com/"]')
        .filter({ hasText: /\(\s*\d{4}\s*\)/ }));
    const count = await s.step("list accounts", async () => {
      await s.see(accounts());
      // The list draws in parts, behind grey placeholders (seen 2026-12-21):
      // count only once two counts a second apart agree.
      let seen = await accounts().count();
      const end = Date.now() + s.opts.stepMs;
      while (Date.now() < end) {
        await p.waitForTimeout(1000);
        const now = await accounts().count();
        if (now === seen) break;
        seen = now;
      }
      return seen;
    });
    // The old page has balance tables; the new one puts each balance in its account link.
    await s.soft("read balances", async () => {
      const banking = p.getByRole("table", { name: /banking/i });
      await s.see(banking.or(accounts()));
      if (await banking.isVisible()) {
        await readAccounts(s, banking, "bank", /^account$/i, /^balance$/i);
        await readAccounts(s, p.getByRole("table", { name: /credit cards/i }), "card", /^account$/i, /^balance$/i);
        return;
      }
      await readRows(s, await accounts().all());
    });
    const list = p.url();
    for (let i = 0; i < count; i++) {
      // An investment account has no export: its address says so, so leave it closed.
      const href = (await accounts().nth(i).getAttribute("href").catch(() => null)) ?? "";
      if (INVESTMENT.test(href)) {
        say("scotiabank", `account ${i + 1}: investment account, no transaction export`, false);
        continue;
      }
      // An account with no download is named as a gap; the next one still runs.
      await s.soft(`account ${i + 1}`, async () => {
        // A real click: these links ignore element.click() from page scripts.
        await s.click(accounts().nth(i));
        // Two account pages seen: "Download transactions" with a dialog, and
        // (2026-12-21) a "Download" menu with "Download as Quicken".
        const dialogButton = p.getByRole("button", { name: /^download transactions$/i });
        const menu = p.getByRole("button", { name: /^download$/i });
        // An investment account shows tabs and has no export (its proof is the monthly statements).
        const investment = p.getByRole("tab", { name: /^overview$/i });
        // An "invest" link opens the bank's other investment site: no export there.
        const elsewhere = p.waitForURL((u) => INVEST_HOSTS.includes(u.host), { timeout: s.opts.stepMs })
          .then(() => true, () => new Promise<boolean>(() => {}));
        if (await Promise.race([elsewhere, s.see(dialogButton.or(menu).or(investment)).then(() => false)])) {
          say("scotiabank", `account ${i + 1}: investment page, no export`, false);
          return;
        }
        if (!(await dialogButton.or(menu).first().isVisible())) {
          say("scotiabank", `account ${i + 1}: investment account, no transaction export`, false);
          return;
        }
        const key = new URL(p.url()).searchParams.get("accountKey") ?? "";
        if (await dialogButton.first().isVisible()) {
          await s.click(dialogButton);
          const dialog = p.getByRole("dialog", { name: /download/i });
          await s.see(dialog);
          await dialog.getByLabel(/quicken|qfx/i).check();
          await s.download(`account-${i + 1}`, "qfx", () => s.click(dialog.getByRole("button", { name: /^download$/i })));
        } else {
          // Ask for every transaction the bank still has; the import drops repeats.
          // The list loads after the page and again after the period changes: an
          // export asked for too soon answers "no transactions" (seen 2026-12-21).
          // This site never goes network idle: wait for the rows to be there and
          // hold still (two counts 500 ms apart), 5 s at most.
          const listed = async () => {
            const rows = p.locator("tbody tr");
            const end = Date.now() + Math.min(s.opts.stepMs, 5000);
            for (let seen = -1; Date.now() < end;) {
              await p.waitForTimeout(500);
              const now = await rows.count();
              if (now > 0 && now === seen) return;
              seen = now;
            }
          };
          await listed();
          const period = p.locator("select").filter({ has: p.locator("option", { hasText: /all available transactions/i }) }).first();
          if (await period.count()) {
            const all = await period.locator("option", { hasText: /all available transactions/i }).first().getAttribute("value");
            if (all !== null) {
              await period.selectOption(all, { force: true });
              await listed();
            }
          }
          await s.click(menu);
          // An empty account answers with a dialog instead of a file: nothing to fetch, not a gap.
          const got = s.download(`account-${i + 1}`, "qfx", () => s.click(p.getByRole("button", { name: /^download as quicken$/i })))
            .then(() => true);
          got.catch(() => {});
          const none = p.getByRole("heading", { name: /^no transactions to download$/i })
            .waitFor({ state: "visible", timeout: s.opts.stepMs })
            .then(() => false, () => new Promise<boolean>(() => {}));
          if (!(await Promise.race([got, none]))) say("scotiabank", `account ${i + 1}: nothing to download`, false);
        }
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
      if (i === count - 1 && !s.opts.monthly) continue;
      await s.step(`back to accounts ${i + 1}`, async () => {
        // A short gap, then back through history: a page load per account can
        // make the bank refuse the browser.
        if (!s.opts.fixtures) await p.waitForTimeout(3000);
        await p.goBack({ timeout: s.opts.stepMs }).catch(() => {});
        const shown = await accounts().first()
          .waitFor({ state: "visible", timeout: Math.min(s.opts.stepMs, 10_000) })
          .then(() => true, () => false);
        if (shown) return;
        // Leaving an investment account, the list can navigate once more while it loads.
        await p.goto(list).catch(async () => {
          await p.waitForTimeout(2000);
          await p.goto(list);
        });
        await s.see(accounts());
      });
    }
    if (!s.opts.monthly) return;
    const plans = await s.step("open smart investor", async () => {
      const links = p.getByRole("link", { name: /^smart investor\b/i });
      return links.count();
    });
    for (let i = 0; i < plans; i++) {
      await s.step(`smart investor statement ${i + 1}`, async () => {
        await s.click(p.getByRole("link", { name: /^smart investor\b/i }).nth(i));
        await s.click(p.getByRole("button", { name: /^more options$/i }));
        await s.click(p.getByRole("menuitem", { name: /^view statements$/i }));
        await s.blobPdf(`smart-investor-${i + 1}`, () =>
          s.click(p.getByRole("link", { name: /^statement\b/i }).first()),
        );
        await s.click(p.getByRole("link", { name: /^accounts$/i }));
      });
    }
  },
};
