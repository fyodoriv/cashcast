// Small helpers the site scripts share.

import type { BalanceKind, Session } from "../site.ts";
import { lastFour, parseCents } from "../site.ts";

// An entire field. A second number, a foreign currency or extra words
// invalidate the reading instead of allowing parseCents to pick a substring.
export const cadField = /^\s*(?:[-−]\s*)?(?:CA)?\$\s*(?:\d{1,3}(?:,\d{3})+|\d+)\.\d{2}(?:\s*CAD)?\s*$/i;

/** YYYY-MM-DD, `days` before `today`. */
export function daysBefore(today: string, days: number): string {
  const d = new Date(`${today}T12:00:00Z`);
  d.setUTCDate(d.getUTCDate() - days);
  return d.toISOString().slice(0, 10);
}

/** Reads every row of an accounts table into balances. A card's table gives
 * a size only: a minus or a CR can mean owed or credit, and the table does not
 * say which. So a card is read unsigned and the download's sign decides. */
export async function readAccounts(
  s: Session,
  table: ReturnType<Session["page"]["getByRole"]>,
  kind: BalanceKind,
  label: RegExp,
  amount: RegExp,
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
    s.balance(key, kind, cents, kind !== "card");
  }
}
