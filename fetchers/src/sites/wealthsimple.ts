// Wealthsimple: sign-in needs the person's passkey (they approve it in the
// window). Balances of chequing and the card, investment totals, one Activity
// export dialog that gives every account's CSV, and (monthly) the newest
// monthly statement CSV of each account. connectors/playbooks/wealthsimple.md
// has the same steps by hand.

import { readFile } from "node:fs/promises";
import type { Download } from "playwright-core";
import { lastFour, parseCents, promo, Stop, type BalanceKind, type Session, type Site } from "../site.ts";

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

/** All accounts gives one combined CSV (seen 2026-12-20), and maybe per-type
 * files after it. One file is enough: wait for the first, then take any more
 * that arrive within a short settle time. No file at all is drift. */
async function collect(s: Session, trigger: () => Promise<void>) {
  const settleMs = 2000;
  const got: Promise<Buffer>[] = [];
  const listener = (dl: Download) => { got.push(dl.path().then((path) => readFile(path))); };
  s.page.on("download", listener);
  try {
    await trigger();
    const start = Date.now();
    while (got.length === 0) {
      if (Date.now() - start > s.opts.stepMs) {
        throw Object.assign(new Error("downloads"), { name: "TimeoutError" });
      }
      await s.page.waitForTimeout(100);
    }
    let seen = got.length;
    for (;;) {
      await s.page.waitForTimeout(settleMs);
      if (got.length === seen) break;
      seen = got.length;
    }
  } finally {
    s.page.off("download", listener);
  }
  let bytes: Buffer[];
  try {
    bytes = await Promise.all(got);
  } catch {
    throw new Stop("blocked", "export dialog");
  }
  for (const [i, b] of bytes.entries()) await s.save(`activity-${i + 1}`, "csv", b);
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
          s.balance(key, kind, cents);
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
    // Two steps, so a stop names which one failed and the saved outline shows
    // what the click opened.
    let legacyDialog = false;
    await s.step("open export", async () => {
      const current = p.getByRole("button", { name: /^download activities$/i });
      const legacy = p.getByRole("button", { name: /^export$/i });
      await s.see(current.or(legacy));
      if (await current.isVisible()) {
        await s.click(current);
        await s.see(p.getByRole("heading", { name: /^download activities$/i }));
        return;
      }
      legacyDialog = true;
      await s.click(legacy);
      await s.see(p.getByRole("dialog", { name: /export/i }));
    });
    await s.step("export dialog", async () => {
      if (!legacyDialog) {
        const dialog = p.getByRole("dialog").filter({ has: p.getByRole("heading", { name: /^download activities$/i }) });
        await p.getByRole("radio", { name: /^csv$/i }).check();
        // Seen 2026-12-20: a period list ("Select period", default Last 3 months).
        const period = dialog.getByRole("combobox", { name: /select period/i });
        if (await period.isVisible()) {
          await s.click(period);
          await s.click(p.getByRole("option", { name: /^last 12 months$/i }));
          if (!/last 12 months/i.test(await period.innerText())) throw new Stop("drift", "export dialog");
        }
        await s.click(p.getByRole("button", { name: /^next$/i }));
        const all = await s.see(dialog.getByRole("checkbox", { name: /^all accounts$/i }));
        await all.check();
        if (await dialog.getByRole("checkbox").count() < 2) throw new Stop("drift", "export dialog");
        await collect(s, () => s.click(dialog.getByRole("button", { name: /^download csv$/i })));
        return;
      }
      const dialog = p.getByRole("dialog", { name: /export/i });
      await dialog.getByLabel(/^all accounts$/i).check();
      await collect(s, () => s.click(dialog.getByRole("button", { name: /^download csv$/i })));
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
