import { createContext } from "react";
import type { Weekly } from "../types";

/** Marks live in the mounted MonthlySession, scoped to one person, day and report revision. */
export type MonthlyMarks = { scope: string; reviewed: string[]; total: number };
export const MonthlyProgress = createContext<
  | (MonthlyMarks & {
      toggle: (name: string, scope: string, total: number) => void;
    })
  | null
>(null);

/** Weekly accepts 99%. The status check carries exact counts while moneywiz.coverage rounds. */
export function bankHistory(report?: Weekly) {
  const unavailable = { complete: false, hint: "Exact history counts unavailable." };
  const check = report?.status?.checks.find((item) => item.id === "moneywiz-coverage");
  if (!report || !check || check.measuredOn !== report.today || check.state === "unknown" || check.state === "blocked")
    return unavailable;
  // Match only the engine's coverage_check value. A format change must leave the review open.
  const counts = /^(\d+) of (\d+) MoneyWiz rows \((\d+\.\d) %\), (\d+) bank rows not in MoneyWiz$/.exec(check.value);
  if (!counts) return unavailable;
  const [, matched, total, percent, missing] = counts.map(Number);
  if (![matched, total, missing].every(Number.isSafeInteger) || !total || matched > total) return unavailable;
  const left = total - matched;
  const gaps = [
    left && `${left} unmatched MoneyWiz record${left === 1 ? "" : "s"}`,
    missing && `${missing} missing bank record${missing === 1 ? "" : "s"}`,
  ].filter(Boolean);
  if (gaps.length) return { complete: false, hint: gaps.join(" · ") };
  if (
    check.state !== "pass" ||
    percent !== 100 ||
    report.moneywiz.error ||
    report.moneywiz.toAdd ||
    (report.moneywiz.coverage && report.moneywiz.coverage.percent !== 100)
  )
    return unavailable;
  return { complete: true, hint: `All ${total} MoneyWiz records matched.` };
}
