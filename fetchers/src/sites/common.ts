// Small helpers the site scripts share.

import type { BalanceKind, Session } from "../site.ts";
import { lastFour, parseCents } from "../site.ts";

/** YYYY-MM-DD, `days` before `today`. */
export function daysBefore(today: string, days: number): string {
  const d = new Date(`${today}T12:00:00Z`);
  d.setUTCDate(d.getUTCDate() - days);
  return d.toISOString().slice(0, 10);
}

/** Reads every row of an accounts table into balances. A card's balance is
 * what it owes; `owedNegative` is true when the site prints debt with a minus. */
export async function readAccounts(
  s: Session,
  table: ReturnType<Session["page"]["getByRole"]>,
  kind: BalanceKind,
  label: RegExp,
  amount: RegExp,
  owedNegative = false,
) {
  for (const row of await s.table(table, label, amount)) {
    let cents: number;
    let key: string;
    try {
      cents = parseCents(row.amount);
      key = lastFour(row.label);
    } catch {
      throw s.classify(Object.assign(new Error("drift"), { name: "TimeoutError" }));
    }
    s.balance(key, kind, kind === "card" && owedNegative ? -cents : cents);
  }
}
