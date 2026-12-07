// Wealthsimple: sign-in needs the person's passkey (they approve it in the
// window). Balances of chequing and the card, investment totals, one Activity
// export dialog that gives every account's CSV, and (monthly) the newest
// monthly statement CSV of each account. connectors/playbooks/wealthsimple.md
// has the same steps by hand.

import { lastFour, parseCents, promo, Stop, type BalanceKind, type Site } from "../site.ts";

const KINDS: [RegExp, BalanceKind][] = [
  [/chequing|cash/i, "bank"],
  [/credit card/i, "card"],
];

/** A plain name for an investment account (no digits): TFSA, RRSP, Crypto… */
function bucket(label: string): string {
  for (const k of ["TFSA", "RRSP", "FHSA", "RESP", "Crypto"]) {
    if (new RegExp(k, "i").test(label)) return k;
  }
  return "Personal";
}

export const wealthsimple: Site = {
  id: "wealthsimple",
  start: "https://my.wealthsimple.com/app/login",
  signedIn: (p) => p.getByRole("heading", { name: /^home$/i }),
  // Passkey only: no password form; the person approves in the window.
  popups: [promo(/new|introducing|offer/i)],
  dialogs: [/export|download/i],
  async run(s) {
    const p = s.page;
    await s.step("read balances", async () => {
      const items = p.getByRole("list", { name: /^accounts$/i }).getByRole("listitem");
      await s.see(items);
      const investments = new Map<string, number>();
      for (const item of await items.all()) {
        const name = (await item.getByRole("heading").first().innerText()).trim();
        const value = await item.getByTestId("account-balance").innerText();
        let cents: number;
        try {
          cents = parseCents(value);
        } catch {
          throw new Stop("drift", "read balances");
        }
        const kind = KINDS.find(([re]) => re.test(name))?.[1];
        if (kind) {
          let key: string;
          try {
            key = lastFour(name);
          } catch {
            throw new Stop("drift", "read balances");
          }
          s.balance(key, kind, cents);
        } else {
          const b = bucket(name);
          investments.set(b, (investments.get(b) ?? 0) + cents);
        }
      }
      for (const [b, cents] of investments) s.balance(b, "investment", cents);
    });
    await s.step("open activity", async () => {
      await s.click(p.getByRole("link", { name: /^activity$/i }));
      await s.see(p.getByRole("heading", { name: /^activity$/i }));
    });
    await s.step("export activity", async () => {
      await s.click(p.getByRole("button", { name: /^export$/i }));
      const dialog = p.getByRole("dialog", { name: /export/i });
      await s.see(dialog);
      await dialog.getByLabel(/^all accounts$/i).check();
      const n = await dialog.getByRole("checkbox", { name: /account/i }).count();
      const names = Array.from({ length: Math.max(1, n - 1) }, (_, i) => `activity-${i + 1}`);
      await s.downloads(names, "csv", () => s.click(dialog.getByRole("button", { name: /^download csv$/i })));
    });
    if (!s.opts.monthly) return;
    await s.step("monthly statements", async () => {
      await s.click(p.getByRole("link", { name: /^documents$/i }));
      const rows = p.getByRole("row", { name: /monthly statement/i });
      await s.see(rows);
      const n = await rows.count();
      for (let i = 0; i < n; i++) {
        await s.download(`statement-${i + 1}`, "csv", () =>
          s.click(rows.nth(i).getByRole("button", { name: /^download csv$/i })),
        );
      }
    });
  },
};
