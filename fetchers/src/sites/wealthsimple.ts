// Wealthsimple (layout seen live in the owner's Chrome): sign-in is by passkey,
// which the person approves in the window. The script reads each investment
// account's total from its link on Home, saves one Activity export dialog's CSVs
// (every account), and (monthly) the newest month's statement CSVs.
// connectors/playbooks/wealthsimple.md has the same steps by hand.

import { cadField } from "./common.ts";
import { MONEY_PAGES } from "../money-guard.ts";
import { parseCents, promo, Stop, type BalanceKind, type Site } from "../site.ts";

/** Which account an Activity CSV belongs to, told from the file: its account column's last
 * four digits against the ones read on the chequing and card pages, or the card layout
 * (a merchant or post date column and no account column). Nothing else is guessed. */
export function accountOf(bytes: Buffer, digits: { bank?: string; card?: string }): "chequing" | "credit-card" | undefined {
  const [head = "", first = ""] = bytes.toString("utf8").replace(/^\uFEFF/, "").split(/\r?\n/);
  const cols = head.split(",").map((c) => c.trim().replace(/^"|"$/g, "").toLowerCase());
  const at = cols.indexOf("account_number");
  if (at >= 0) {
    const four = (first.split(",")[at] ?? "").match(/(\d{4})\D*$/)?.[1];
    if (!four || digits.bank === digits.card) return undefined;
    if (four === digits.bank) return "chequing";
    return four === digits.card ? "credit-card" : undefined;
  }
  return cols.includes("merchant") || cols.includes("post_date") ? "credit-card" : undefined;
}

/** A plain name for an investment account (no digits): TFSA, RRSP, Crypto… */
function bucket(label: string): string | undefined {
  for (const k of ["TFSA", "RRSP", "FHSA", "RESP", "Crypto"]) {
    if (new RegExp(`(?<![a-z])${k}(?![a-z])`, "i").test(label)) return k;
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
    // Last four digits read on the chequing and card pages; the export files are told apart by them.
    const lastFour: { bank?: string; card?: string } = {};
    const p = s.page;
    const rail = (name: RegExp) => p.getByRole("menuitem", { name }).or(p.getByRole("link", { name }));
    let ambiguous = "";
    let cash: { kind: BalanceKind; href: string }[] = [];
    await s.soft("read balances", async () => {
      await s.click(rail(/(^|, )home$/i));
      await s.see(p.getByRole("heading", { name: /^investments$/i }));
      // Seen live: an account link has no text; its name and amount are in its list item.
      // Investments are grouped by type (a button, then the accounts), or stand alone.
      const page = await p.evaluate(() => {
        const lines = (e: Element) => ((e as HTMLElement).innerText || "").split("\n").map((x) => x.trim()).filter(Boolean);
        const one = (li: Element) => {
          const l = lines(li);
          return { name: l[0] ?? "", amount: l.find((x) => /\$\s*[\d,]+\.\d{2}/.test(x)) ?? "" };
        };
        const spend = [...document.querySelectorAll('a[href*="/app/account-details/"]')]
          .map((a) => ({ name: lines(a.closest("li") ?? a)[0] ?? "", href: a.getAttribute("href") ?? "" }));
        const h = [...document.querySelectorAll("h2")].find((e) => /^investments$/i.test((e.textContent ?? "").trim()));
        let c: Element | null = h?.parentElement ?? null;
        while (c && !c.querySelector("ul")) c = c.parentElement;
        const items = [...(c?.querySelector("ul")?.children ?? [])].map((li) => {
          const button = li.querySelector(":scope > div > button");
          const inner = [...li.querySelectorAll("ul > li")];
          return button && inner.length
            ? { group: lines(button).join(" "), accounts: inner.map(one) }
            : { group: "", accounts: [one(li)] };
        });
        return { spend, items };
      });
      // Chequing and the card: their own pages show the last digits and the balance together.
      cash = page.spend.flatMap((a): { kind: BalanceKind; href: string }[] =>
        /^(chequing|cash)/i.test(a.name) ? [{ kind: "bank", href: a.href }] : /^credit card/i.test(a.name) ? [{ kind: "card", href: a.href }] : []);
      const investments = new Map<string, number>();
      const plain = new Map<string, number>();
      for (const item of page.items) {
        for (const a of item.accounts) {
          const b = bucket(item.group || a.name);
          // A named account (a nickname) can be held for someone else: never counted as Personal.
          const named = b === "Personal" && !/^non-registered( account)?$/i.test(a.name);
          // Leaving it out is the rule, not a fault: the bank is still done.
          if (named) continue;
          if (!b) {
            ambiguous ||= "other name";
            continue;
          }
          let cents: number;
          try {
            cents = parseCents(a.amount);
          } catch {
            throw new Stop("drift", "read balances");
          }
          plain.set(b, (plain.get(b) ?? 0) + (b === "Personal" ? 1 : 0));
          investments.set(b, (investments.get(b) ?? 0) + cents);
        }
      }
      for (const [b, cents] of investments) {
        // Two plain Personal accounts: one can be held for someone else. Never sum them.
        if ((plain.get(b) ?? 0) > 1) ambiguous ||= "two of one type";
        else s.balance(b, "investment", cents);
      }
    });
    for (const { kind, href } of cash) {
      await s.soft("read bank and card balances", async () => {
        await s.click(rail(/(^|, )home$/i));
        await s.click(p.locator(`a[href="${href}"]`));
        // The card page also has headings for rewards and pending activity.
        // Read only the value attached to Total balance, even while it loads.
        const digits = p.getByRole("button", {
          name: kind === "bank" ? /view account details/i : /^(?:manage card|view card details)\b/i,
        });
        // The control can render before the masked account number inside it.
        // Wait for a possible ending, then verify all controls and both labels.
        const ending = /(?:^|\D)\d{4}\s*$/;
        await s.see(digits.filter({ hasText: ending }).or(digits.and(p.getByRole("button", { name: ending }))));
        const four = await digits.evaluateAll((buttons) => {
          if (buttons.length !== 1) return;
          const button = buttons[0] as HTMLElement;
          const tails = [button.innerText, button.getAttribute("aria-label")]
            .map(text => text?.match(/(?:^|\D)(\d{4})\s*$/)?.[1]).filter(Boolean);
          return new Set(tails).size === 1 ? tails[0] : undefined;
        });
        if (!four) throw new Stop("drift", s.current);
        // The export can be identified even if its balance is unavailable.
        if (kind === "bank" || kind === "card") lastFour[kind] = four;
        const amount = kind === "card"
          ? p.getByText(/^total balance$/i).filter({ visible: true })
            .locator("xpath=following-sibling::*[1]").filter({ hasText: cadField, visible: true })
          : p.getByRole("heading").filter({ hasText: cadField, visible: true });
        await s.see(amount);
        const values = await amount.allInnerTexts();
        if (values.length !== 1 || !cadField.test(values[0])) throw new Stop("drift", s.current);
        s.balance(four, kind, parseCents(values[0]), kind !== "card");
      });
    }
    await s.soft("read other investment balances", async () => {
      if (ambiguous) throw new Stop("drift", "read other investment balances");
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
      // Seen live: each box is a styled span plus a native input; count and drive one of each.
      const all = p.getByRole("checkbox", { name: /^all accounts$/i }).first();
      await s.see(all);
      const box = p.getByRole("dialog").filter({ has: all });
      const scope = (await box.count()) ? box : p;
      if (!(await all.isChecked())) await all.check();
      const count = (await scope.locator("input[type=checkbox]").count()) - 1;
      if (count < 1) throw new Stop("drift", "export activity");
      // Seen live: the files can be fewer than the boxes. Keep what arrives, name a shortfall.
      const names = Array.from({ length: count + 4 }, (_, i) => `activity-${i + 1}`);
      // The import finds an account by its file name, so each file is named for its account,
      // told from the file itself, never from the order the site gives them in.
      const used = new Set<string>();
      let unidentified = 0;
      let duplicates = 0;
      const name = (bytes: Buffer, i: number) => {
        const account = accountOf(bytes, lastFour);
        if (account && !used.has(account)) {
          used.add(account);
          return `${account}-activities`;
        }
        if (account) duplicates++;
        else unidentified++;
        return names[i];
      };
      const got = await s.downloads(names, "csv", () => s.click(scope.getByRole("button", { name: /^download csv$/i })), { settleMs: 2500, name });
      if (got < count) s.gaps.push("export activity");
      if (unidentified || duplicates) s.gaps.push("name activity files");
      // A partial download returns normally, so the step error handler never
      // captures it. Keep only counts and the same masked outline as for drift.
      if (got < count || unidentified || duplicates) {
        s.notes.push(`account boxes: ${count}, files: ${got}, unidentified: ${unidentified}, duplicate names: ${duplicates}`);
        await s.outline(got < count ? "export activity" : "name activity files").catch(() => {});
      }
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
