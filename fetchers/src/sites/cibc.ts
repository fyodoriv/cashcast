// CIBC Online Banking: balances from My Accounts, one QFX per account from
// the Download transactions form (account, date range, Quicken format).
// connectors/playbooks/cibc.md describes the same steps by hand.

import { parseCents, promo, Stop, type Session, type Site } from "../site.ts";
import { MONEY_PAGES } from "../money-guard.ts";
import { cadField, daysBefore, readAccounts } from "./common.ts";

const grouped = (p: Parameters<Site["signedIn"]>[0]) => p.locator("body")
  .filter({ has: p.getByRole("heading", { name: /^deposit accounts$/i }) })
  .filter({ has: p.getByRole("link", { name: /^download transactions$/i }) });

// Take one snapshot. Account rows and the download menu may be sorted differently.
async function groupedBalances(s: Session) {
  const labels = s.page.getByText(/^(current )?balance:?$/i).filter({ visible: true });
  // The menu can appear first, and each account can load at a different time.
  // Share a deadline. Missing balances must not prevent statement downloads.
  const deadline = Date.now() + Math.min(s.opts.stepMs, 2000);
  const remaining = () => Math.max(1, deadline - Date.now());
  try {
    await labels.first().waitFor({ state: "visible", timeout: remaining() });
    await Promise.all((await labels.all()).map(label => label.locator("xpath=following-sibling::*[1]")
      .filter({ hasText: cadField }).waitFor({ state: "visible", timeout: remaining() })));
  } catch (e) {
    if (!(e instanceof Error) || e.name !== "TimeoutError") throw e;
  }
  const rows = await s.page.getByRole("heading").evaluateAll((headings) => {
    const group = 'section, article, li, [role="listitem"], [role="region"]';
    const visible = (el: Element) => el.getClientRects().length && getComputedStyle(el).visibility === "visible";
    const shown = headings.filter(visible);
    return shown.map((heading) => {
      const title = (heading as HTMLElement).innerText.trim();
      const root = heading.closest(group);
      // Compact Home rows have a separate number beside the heading. Never
      // search the whole region for an amount or return the full number.
      const number = heading.parentElement?.nextElementSibling;
      if (root?.matches('[role="region"]') && heading.matches("h3") && heading.querySelector(":scope > a") &&
          number instanceof HTMLSpanElement && visible(number) && /\d{4}/.test(number.innerText)) {
        const headers = shown.filter(h => h.matches("h2") && h.closest(group) === root);
        const section = headers.length === 1 ? (headers[0] as HTMLElement).innerText.trim() : "";
        const compactCard = /^credit cards$/i.test(section);
        const digits = number.innerText.trim();
        const known = compactCard ? /^\d{4}(?:\s+\d{4}){3}$/.test(digits) :
          /^deposit accounts$/i.test(section) && /^\d{5}-\d{2}-\d{5}$/.test(digits);
        if (!known || !title || /\d{4}/.test(title)) return { title };
        const key = digits.slice(-4);
        const row = number.closest("div:has(> div + div > p)");
        const label = row?.children[0];
        const value = row?.children[1];
        const amount = value?.firstElementChild;
        const compact = (s: string) => s.replace(/\s/g, "");
        if (!row || row.closest(group) !== root || row.querySelector(group) || row.children.length !== 2 ||
            !(label instanceof HTMLElement) || !label.contains(heading) || !label.contains(number) ||
            compact(label.innerText) !== compact(title + digits) ||
            !(value instanceof HTMLElement) || value.childElementCount !== 1 ||
            !(amount instanceof HTMLParagraphElement) || !visible(amount) || amount.childElementCount ||
            value.innerText.trim() !== amount.innerText.trim()) return { title, key };
        return { title, key, compactCard, amount: amount.innerText };
      }
      if (!root || shown.some(h => h !== heading && root.contains(h))) return { title };
      const fields = [...root.querySelectorAll<HTMLElement>("dt, p, span, div, th, label")]
        .filter(el => visible(el) && el.closest(group) === root && /^(current )?balance:?$/i.test(el.innerText.trim())
          && !el.querySelector("dt, p, span, div, th, label"));
      const value = fields.length === 1 ? fields[0].nextElementSibling : null;
      if (!(value instanceof HTMLElement) || !visible(value) || value.closest(group) !== root ||
          value.querySelector(group)) return { title };
      return { title, amount: value.innerText };
    });
  });
  const keys = rows.map(({ title, key }) => key ?? title.match(/(?:^|\D)(\d{4})$/)?.[1]);
  for (const [i, { title, amount, compactCard }] of rows.entries()) {
    const key = keys[i];
    if (!key || keys.filter(k => k === key).length !== 1 || !amount || !cadField.test(amount)) continue;
    const card = compactCard || /\b(?:visa|mastercard|credit card)\b/i.test(title);
    const bank = /\b(?:chequing|savings)\b/i.test(title);
    if (bank === card || (compactCard !== undefined && card !== compactCard)) continue;
    if (/\b(?:USD\b|U\.?S(?:\b|\$))/i.test(title)) continue;
    s.balance(key, card ? "card" : "bank", parseCents(amount), !card);
  }
}

export const cibc: Site = {
  id: "cibc",
  start: "https://www.cibconline.cibc.com/",
  signedIn: (p) => p.getByRole("heading", { name: /^my accounts$/i }).or(grouped(p)),
  // Seen 2026-12-21 (masked outline; our reading of its word lengths).
  errorPage: (p) => p.getByRole("heading", { name: /sorry, there.s been an error/i }),
  signIn: {
    username: (p) => p.getByLabel(/card number/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^sign on$/i }),
  },
  // A promotion shows after sign-in (seen 2026-12-06).
  popups: [promo(/offer|special|pre-approved|new for you|limited time/i)],
  moneyPages: MONEY_PAGES,
  async run(s) {
    const p = s.page;
    const account = p.getByRole("combobox", { name: /^account:?$/i });
    await s.soft("read balances", async () => {
      if (await grouped(p).isVisible()) {
        await s.outline("read balances").catch(() => {});
        return groupedBalances(s);
      }
      await readAccounts(s, p.getByRole("table", { name: /bank accounts/i }), "bank", /^account$/i, /^balance$/i);
      await readAccounts(s, p.getByRole("table", { name: /credit cards/i }), "card", /^account$/i, /^balance$/i);
    });
    await s.step("open download form", async () => {
      // On the new home page the link can be missing for a while; Account Details
      // has it too (seen 2026-12-21).
      const link = p.getByRole("link", { name: /^download transactions$/i }).locator("visible=true").first();
      if (!(await link.waitFor({ state: "visible", timeout: Math.min(s.opts.stepMs, 10_000) }).then(() => true, () => false))) {
        await s.click(p.getByRole("link", { name: /^account details$/i }).locator("visible=true").first());
      }
      await s.click(link);
      await s.see(p.getByRole("heading", { name: /^download transactions$/i }));
    });
    const accounts = await s.step("list accounts", async () => {
      const select = await s.see(account);
      const values = await select.locator("option").evaluateAll((os) =>
        os.filter((o) => !/^choose an account$/i.test(o.textContent?.trim() ?? "")).map((o) => (o as HTMLOptionElement).value).filter((v) => v !== ""),
      );
      if (values.length === 0) throw Object.assign(new Error("no accounts"), { name: "TimeoutError" });
      return values;
    });
    for (const [i, value] of accounts.entries()) {
      await s.soft(`download account ${i + 1}`, async () => {
        // The card swaps in its own form a moment after it is picked. The old one is
        // still on screen and starts no download (seen 2026-12-21). Both look alike,
        // so judge by the outcome: no file means fill the new form and ask once more.
        const get = async () => {
          // Picking the same account again would swap the form again: leave it.
          if ((await account.inputValue()) !== value) await account.selectOption(value);
          const software = p.getByRole("combobox", { name: /^financial management software:?$/i });
          const from = p.getByLabel(/^from$/i).filter({ visible: true });
          // Selecting an account can replace the form after selectOption resolves.
          await s.see(software.or(from));
          if (await software.isVisible()) {
            const all = p.getByRole("radio", { name: /^all available$/i });
            if (!(await all.isChecked())) await s.click(p.getByText(/^all available$/i));
            if (!(await all.isChecked())) throw new Stop("drift", s.current);
            await software.selectOption({ label: "Quicken" });
            await s.download(`account-${i + 1}`, "qfx", () => s.click(p.getByRole("button", { name: /^download transactions$/i })));
            return;
          }
          await from.fill(daysBefore(s.opts.today, 90));
          await p.getByLabel(/^to$/i).fill(s.opts.today);
          await p.getByLabel(/^format$/i).selectOption({ label: "Quicken (QFX)" });
          await s.download(`account-${i + 1}`, "qfx", () => s.click(p.getByRole("button", { name: /^download$/i })));
        };
        await get().catch(async (e) => {
          if (!(e instanceof Error && e.name === "TimeoutError")) throw e;
          await get();
        });
      });
    }
  },
};
