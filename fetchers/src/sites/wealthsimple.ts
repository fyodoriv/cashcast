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

function dashboard(p: Parameters<Site["signedIn"]>[0]) {
  return p.locator("body")
    .filter({ has: p.getByRole("menuitem", { name: /^activity$/i }) })
    .filter({ has: p.getByRole("button", { name: /^add account$/i }) });
}

export const wealthsimple: Site = {
  id: "wealthsimple",
  start: "https://my.wealthsimple.com/app/login",
  signedIn: (p) => p.getByRole("heading", { name: /^home$/i }).or(dashboard(p)),
  // Passkey only: no password form; the person approves in the window.
  popups: [promo(/new|introducing|offer/i)],
  dialogs: [/export|download/i],
  async run(s) {
    const p = s.page;
    await s.step("read balances", async () => {
      const items = p.getByRole("list", { name: /^accounts$/i }).getByRole("listitem");
      // The grouped dashboard omits account digits. Export activity without
      // assigning balances to accounts by position or display name.
      if (await dashboard(p).isVisible() && !(await items.first().isVisible())) return;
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
          s.balance(key, kind, cents, kind !== "card");
        } else {
          const b = bucket(name);
          investments.set(b, (investments.get(b) ?? 0) + cents);
        }
      }
      for (const [b, cents] of investments) s.balance(b, "investment", cents);
    });
    await s.step("open activity", async () => {
      await s.click(p.getByRole("link", { name: /^activity$/i })
        .or(p.getByRole("menuitem", { name: /^activity$/i })));
      await s.see(p.getByRole("heading", { name: /^activity$/i }));
    });
    await s.step("export activity", async () => {
      const current = p.getByRole("button", { name: /^download activities$/i });
      const legacy = p.getByRole("button", { name: /^export$/i });
      await s.see(current.or(legacy));
      if (await current.isVisible()) {
        await s.click(current);
        await s.see(p.getByRole("heading", { name: /^download activities$/i }));
        await p.getByRole("radio", { name: /^csv$/i }).check();
        await s.click(p.getByRole("button", { name: /^next$/i }));
        const dialog = p.getByRole("dialog").filter({ has: p.getByRole("heading", { name: /^download activities$/i }) });
        const all = await s.see(dialog.getByRole("checkbox", { name: /^all accounts$/i }));
        await all.check();
        const count = await dialog.getByRole("checkbox").count() - 1;
        if (count < 1) throw new Stop("drift", "export activity");
        const names = Array.from({ length: count }, (_, i) => `activity-${i + 1}`);
        await s.downloads(names, "csv", () => s.click(dialog.getByRole("button", { name: /^download csv$/i })));
        return;
      }
      await s.click(legacy);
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
