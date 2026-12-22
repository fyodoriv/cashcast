// Wealthsimple (layout seen live in the owner's Chrome): sign-in is by passkey,
// which the person approves in the window. The script reads each investment
// account's total from its link on Home, saves one Activity export dialog's CSVs
// (every account), and (monthly) the newest month's statement CSVs.
// connectors/playbooks/wealthsimple.md has the same steps by hand.

import { MONEY_PAGES } from "../money-guard.ts";
import { parseCents, promo, Stop, type Site } from "../site.ts";

/** A plain name for an investment account (no digits): TFSA, RRSP, Crypto… */
function bucket(label: string): string | undefined {
  for (const k of ["TFSA", "RRSP", "FHSA", "RESP", "Crypto"]) {
    if (new RegExp(`\\b${k}\\b`, "i").test(label)) return k;
  }
  return /non-registered|personal/i.test(label) ? "Personal" : undefined;
}

function dashboard(p: Parameters<Site["signedIn"]>[0]) {
  return p.locator("body")
    .filter({ has: p.getByRole("menuitem", { name: /^activity$/i }) })
    .filter({ has: p.getByRole("button", { name: /^add account$/i }) });
}

/** Seen live: Home, Activity, Documents and account pages. The rail also has a
 * transfers page. The trade and funding paths are our guess, not addresses seen. */
const MONEY = new RegExp(`${MONEY_PAGES.source}|\\/app\\/(?:trade|orders?|funding|add-money|send)(?=[\\/?#]|$)`, "i");

const MONTHS = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

export const wealthsimple: Site = {
  id: "wealthsimple",
  start: "https://my.wealthsimple.com/app/login",
  // The owner's signed-in Chrome opens Home straight away (seen live).
  home: "https://my.wealthsimple.com/app/home",
  signedIn: (p) => p.getByRole("heading", { name: /^home$/i }).or(dashboard(p)),
  // A greeting can replace the Home heading; the address stays /app/home (seen live).
  signedInAddress: { host: "my.wealthsimple.com", path: "/app/home" },
  // Passkey only: no password form; the person approves in the window.
  popups: [promo(/new|introducing|offer/i)],
  moneyPages: MONEY,
  dialogs: [/export|download/i],
  async run(s) {
    const p = s.page;
    const rail = (name: RegExp) => p.getByRole("menuitem", { name }).or(p.getByRole("link", { name }));
    let ambiguous = "";
    let noDigits = false;
    await s.soft("read balances", async () => {
      await s.click(rail(/^home$/i));
      const links = p.locator('a[href*="/app/account-details/"]');
      await s.see(links);
      // Each account is one link: its name and its amount sit in the same link.
      const seen = await links.evaluateAll((as) =>
        as.filter((a) => (a as HTMLElement).offsetParent !== null).map((a) => ({
          text: ((a as HTMLElement).innerText || "").replace(/\s+/g, " ").trim(),
          href: a.getAttribute("href") ?? "",
        })),
      );
      const investments = new Map<string, number>();
      const plain = new Map<string, number>();
      for (const link of [...new Map(seen.map((l) => [l.href, l])).values()]) {
        const label = link.text.replace(/[-−]?\s*\(?\$?\s*\d[\d,]*\.\d{2}\)?/g, " ").replace(/\s+/g, " ").trim();
        if (/chequing|cash|credit card/i.test(label)) {
          noDigits = true; // the page shows no account digits: a balance would be a guess
          continue;
        }
        const b = bucket(label);
        if (!b) {
          ambiguous ||= "read an account with another name";
          continue;
        }
        plain.set(b, (plain.get(b) ?? 0) + 1);
        let cents: number;
        try {
          cents = parseCents(link.text);
        } catch {
          throw new Stop("drift", "read balances");
        }
        investments.set(b, (investments.get(b) ?? 0) + cents);
      }
      for (const [b, cents] of investments) {
        // Two accounts of one type: one can be held for someone else. Never sum them.
        if ((plain.get(b) ?? 0) > 1) ambiguous ||= "read personal balance (two accounts)";
        else s.balance(b, "investment", cents);
      }
    });
    await s.soft("read bank and card balances", async () => {
      if (noDigits) throw new Stop("drift", "read bank and card balances");
    });
    await s.soft("read personal balance (two accounts)", async () => {
      if (ambiguous) throw new Stop("drift", ambiguous);
    });
    await s.step("open activity", async () => {
      await s.click(rail(/^activity$/i));
      await s.see(p.getByRole("heading", { name: /^activity$/i }));
    });
    await s.step("export activity", async () => {
      await s.click(p.getByRole("button", { name: /^download activities$/i }));
      await s.see(p.getByRole("heading", { name: /^download activities$/i }));
      const csv = p.getByRole("radio", { name: /^csv$/i });
      if (!(await csv.isChecked())) await csv.check();
      await s.click(p.getByRole("button", { name: /^next$/i }));
      // The second step has no heading: find the dialog by its All accounts box.
      const all = p.getByRole("checkbox", { name: /^all accounts$/i });
      await s.see(all);
      const box = p.getByRole("dialog").filter({ has: all });
      const scope = (await box.count()) ? box : p;
      if (!(await all.isChecked())) await all.check();
      const count = (await scope.getByRole("checkbox").count()) - 1;
      if (count < 1) throw new Stop("drift", "export activity");
      // Seen live: the files can be fewer than the boxes. Keep what arrives, name a shortfall.
      const names = Array.from({ length: count + 4 }, (_, i) => `activity-${i + 1}`);
      const got = await s.downloads(names, "csv", () => s.click(scope.getByRole("button", { name: /^download csv$/i })), { settleMs: 2500 });
      if (got < count) s.gaps.push("export activity");
    });
    if (!s.opts.monthly) return;
    await s.soft("monthly statements", async () => {
      await s.click(p.getByRole("button", { name: /profile/i }));
      await s.click(p.getByRole("menuitem", { name: /documents/i }));
      await s.click(p.getByRole("button", { name: /^statements$/i }));
      const csv = p.getByRole("button", { name: /^csv$/i });
      await s.see(csv);
      // The newest month, read from each row (or the header above it). No month, no guess.
      const months = await csv.evaluateAll((buttons, names) => {
        const find = (text: string) => {
          const m = text.match(new RegExp(`\\b(${names.join("|")})[a-z]*\\.?\\s+(\\d{4})\\b`, "i"));
          return m ? `${m[2]}-${String(names.indexOf(m[1].toLowerCase()) + 1).padStart(2, "0")}` : "";
        };
        const isCsv = (e: Element) => e.tagName === "BUTTON" && (e.textContent ?? "").trim().toLowerCase() === "csv";
        const count = (e: Element) => [...e.querySelectorAll("button")].filter(isCsv).length;
        return buttons.map((b) => {
          let row: Element = b;
          while (row.parentElement && count(row.parentElement) === 1) row = row.parentElement;
          const own = find((row as HTMLElement).innerText ?? "");
          if (own) return own;
          for (let up: Element | null = row, i = 0; up && i < 3; up = up.parentElement, i++) {
            for (let sib = up.previousElementSibling; sib; sib = sib.previousElementSibling) {
              const m = find((sib as HTMLElement).innerText ?? "");
              if (m) return m;
            }
          }
          return "";
        });
      }, MONTHS);
      const newest = months.filter(Boolean).sort().at(-1);
      if (!newest) throw new Stop("drift", "monthly statements");
      const rows = months.flatMap((m, i) => (m === newest ? [i] : []));
      for (const [n, i] of rows.entries()) {
        await s.download(`statement-${n + 1}`, "csv", () => s.click(csv.nth(i)));
      }
    });
  },
};
