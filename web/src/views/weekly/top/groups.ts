import { dayLabel } from "../../../format";
import type { SyncCheck } from "../../../types";

/** The order the groups read in: what blocks the weekly most comes first. */
export const GROUP_ORDER = ["Downloads", "MoneyWiz", "Investments", "Forecast", "Data", "Tasks", "Access"];

export interface CheckGroup {
  name: string;
  checks: SyncCheck[];
  passed: SyncCheck[];
  open: SyncCheck[];
}

/** The checks by group, known groups first in a fixed order, then any other group by name. */
export function groupChecks(checks: SyncCheck[]): CheckGroup[] {
  const by = new Map<string, SyncCheck[]>();
  for (const c of checks) by.set(c.group || "Other", [...(by.get(c.group || "Other") ?? []), c]);
  const rank = (n: string) => {
    const i = GROUP_ORDER.indexOf(n);
    return i < 0 ? GROUP_ORDER.length : i;
  };
  return [...by.entries()]
    .sort(([a], [b]) => rank(a) - rank(b) || a.localeCompare(b))
    .map(([name, list]) => ({
      name,
      checks: list,
      passed: list.filter((c) => c.state === "pass"),
      open: list.filter((c) => c.state !== "pass"),
    }));
}

/** Who must act on the checks that are not finished: a blocked check is always the person's. */
export function whoCounts(open: SyncCheck[]): { you: number; agent: number } {
  const you = open.filter((c) => c.state === "blocked" || c.next.who === "you").length;
  return { you, agent: open.length - you };
}

/** "today", "yesterday", "3 days ago", or the short date a week or more back. */
export function relDay(iso: string | null, today?: string): string {
  if (!iso) return "no date";
  if (!today) return dayLabel(iso);
  const days = Math.round((Date.parse(`${today}T00:00:00Z`) - Date.parse(`${iso}T00:00:00Z`)) / 86_400_000);
  if (Number.isNaN(days) || days < 0 || days > 6) return dayLabel(iso);
  if (days === 0) return "today";
  if (days === 1) return "yesterday";
  return `${days} days ago`;
}

/** The oldest measured day among the checks, or null when none has one. */
export function oldestMeasured(checks: SyncCheck[]): string | null {
  const days = checks.map((c) => c.measuredOn).filter((d): d is string => !!d);
  return days.length === 0 ? null : days.reduce((a, b) => (a < b ? a : b));
}

/** The service key of a download or balance check ("download-cibc" gives "cibc"), else null. */
function serviceOf(c: SyncCheck): { key: string; kind: "file" | "balance" } | null {
  const m = /^(download|balance)-(.+)$/.exec(c.id);
  return m ? { key: m[2], kind: m[1] === "download" ? "file" : "balance" } : null;
}

/** One line per bank for the passed download checks: "CIBC: file today, balance yesterday". */
export function downloadLines(passed: SyncCheck[], today?: string): { key: string; text: string }[] {
  const banks = new Map<string, { name: string; parts: string[] }>();
  for (const c of passed) {
    const s = serviceOf(c);
    if (!s) continue;
    const bank = banks.get(s.key) ?? { name: c.label.split(":")[0], parts: [] };
    bank.parts.push(`${s.kind} ${relDay(c.measuredOn, today)}`);
    banks.set(s.key, bank);
  }
  return [...banks.entries()].map(([key, b]) => ({
    key,
    // "file" always reads before "balance".
    text: `${b.name}: ${b.parts.sort().reverse().join(", ")}`,
  }));
}

/** A long cause as its first clause and the rest, one entry per part. */
export function splitCause(why: string): { lead: string; rest: string[] } {
  const parts = why
    .split(/;\s+|\s\|\s/)
    .map((p) => p.trim())
    .filter(Boolean);
  return { lead: parts[0] ?? "", rest: parts.slice(1) };
}

/** "3 need you": the count and the right verb. */
export function needWord(n: number, who: "you" | "the agent"): string {
  return `${n} ${n === 1 ? "needs" : "need"} ${who}`;
}
