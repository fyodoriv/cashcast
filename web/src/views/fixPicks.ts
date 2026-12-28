import type { FixRow } from "../types";
import type { Decision } from "./FixCategories";

/** Picks the owner made but has not applied yet, kept in this browser only and per person. */
const storeKey = (user: string) => `cashcast-fix-picks:${user}`;

interface Saved {
  /** The row's id and a short fingerprint of its day, amount and account: a changed row does not match. */
  gid: string;
  fp: string;
  d: Decision;
  /** The linked row's id, for a transfer pick. */
  pairGid?: string;
}

/** A fingerprint, not the row text: enough to see that a row changed, nothing a reader can use. */
function fingerprint(r: FixRow): string {
  const evidence = [r.merchant, r.bank_text, r.processor_hint];
  const detail = evidence.some(Boolean) ? JSON.stringify(evidence) : "";
  const text = `${r.day}|${r.cents}|${r.currency}|${r.account}|${r.text}${detail}`;
  let h = 5381;
  for (let i = 0; i < text.length; i++) h = ((h << 5) + h + text.charCodeAt(i)) | 0;
  return (h >>> 0).toString(36);
}

export function savePicks(user: string, rows: FixRow[], decisions: Record<string, Decision>): void {
  const byPk = new Map(rows.map((r) => [String(r.pk), r]));
  const saved: Saved[] = [];
  for (const [pk, d] of Object.entries(decisions)) {
    const row = byPk.get(pk);
    if (!row?.gid) continue;
    // The pick a link replaced is not kept: only what the owner sees now.
    const clean: Decision = d.kind === "transfer" ? { ...d, was: undefined } : d;
    const pair = d.kind === "transfer" && d.pair !== undefined ? byPk.get(String(d.pair)) : undefined;
    saved.push({
      gid: row.gid,
      fp: fingerprint(row),
      d: JSON.parse(JSON.stringify(clean)),
      ...(pair ? { pairGid: pair.gid } : {}),
    });
  }
  try {
    if (saved.length === 0) localStorage.removeItem(storeKey(user));
    else localStorage.setItem(storeKey(user), JSON.stringify(saved));
  } catch {
    // A full or blocked store only means picks are not kept; the page still works.
  }
}

export function forgetPicks(user: string): void {
  try {
    localStorage.removeItem(storeKey(user));
  } catch {
    // Nothing to forget.
  }
}

/** A delete or a moved link needs its proof today: the row's card must still offer the very same one. */
function stillOffered(row: FixRow, d: Decision): boolean {
  const choices = row.story?.card?.choices ?? [];
  if (d.kind === "delete") return choices.some((c) => c.action === "delete" && c.other_gid === d.copy_of);
  if (d.kind === "transfer" && !d.false_gid && d.other_gid && row.story?.card) {
    return row.story.others.some((o) => o.gid === d.other_gid && o.linkable && !o.linked);
  }
  if (d.kind !== "transfer" || !d.false_gid) return true;
  return choices.some((c) => c.action === "relink" && c.other_gid === d.other_gid && c.false_gid === d.false_gid);
}

/** A note that this browser staged a file for this person, so a later change clears it. */
const stagedKey = (user: string) => `cashcast-fix-staged:${user}`;

export function markStaged(user: string): void {
  try {
    localStorage.setItem(stagedKey(user), "1");
  } catch {
    // Without the note the next preview still writes exactly the page's picks.
  }
}

/** True once after `markStaged`: the caller then clears the staged file. */
export function takeStaged(user: string): boolean {
  try {
    const was = localStorage.getItem(stagedKey(user)) !== null;
    localStorage.removeItem(stagedKey(user));
    return was;
  } catch {
    return false;
  }
}

export function restorePicks(
  user: string,
  rows: FixRow[],
): { decisions: Record<string, Decision>; restored: number; dropped: number } {
  let saved: Saved[] = [];
  try {
    const raw = localStorage.getItem(storeKey(user));
    const parsed: unknown = raw ? JSON.parse(raw) : [];
    if (Array.isArray(parsed)) saved = parsed as Saved[];
  } catch {
    return { decisions: {}, restored: 0, dropped: 0 };
  }
  const byGid = new Map(rows.filter((r) => r.gid).map((r) => [r.gid, r]));
  const same = (s: Saved) => {
    const row = byGid.get(s.gid);
    return row && fingerprint(row) === s.fp ? row : undefined;
  };
  const decisions: Record<string, Decision> = {};
  let dropped = 0;
  for (const s of saved) {
    const row = same(s);
    if (!row || !s.d || typeof s.d !== "object" || !stillOffered(row, s.d)) {
      dropped++;
      continue;
    }
    if (s.d.kind === "transfer" && s.pairGid) {
      const mate = byGid.get(s.pairGid);
      const mateSaved = saved.find((x) => x.gid === s.pairGid);
      if (!mate || !mateSaved || !same(mateSaved) || !mateSaved.d || !stillOffered(mate, mateSaved.d)) {
        dropped++;
        continue;
      }
      decisions[String(row.pk)] = { ...s.d, pair: mate.pk };
    } else if (s.d.kind === "transfer" && s.d.pair !== undefined) {
      dropped++;
    } else {
      decisions[String(row.pk)] = s.d;
    }
  }
  return { decisions, restored: Object.keys(decisions).length, dropped };
}
