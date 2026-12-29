import type { Plan, Weekly } from "../types";
import { verified } from "./weekly/data/InvestingSection";

export const evidence = {
  Import: ["banksync", "Bank sync"],
  Statements: ["credit", "Card targets"],
  "Bank minimums": ["alternatives", "Account fees"],
  "Rent charges": ["cashback", "Rent limits"],
  "Credit scores": ["credit", "Credit"],
  "Cash sweep": ["forecast?section=strategy", "Investment checks"],
  "Cash back": ["cashback", "Card rewards"],
  Budget: ["budget", "Budget"],
} as const;

export const topics = Object.keys(evidence) as (keyof typeof evidence)[];

export function knownReview(plan: Plan) {
  const text = plan.sections.find((s) => s.id === "review")?.markdown ?? "";
  const lines = text.match(/^\d+\. .+$/gm) ?? [];
  return (
    lines.length === topics.length &&
    topics.every((name) => lines.some((l) => l.replace(/^\d+\. /, "").startsWith(`${name}: `)))
  );
}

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

type Result = [state: "Verified" | "Not applicable" | "Unverified" | "On hold", detail: string];
type Results = Record<keyof typeof evidence, Result>;
const validCount = (n: number) => Number.isSafeInteger(n) && n >= 0;

/** Use the same current, revision-checked report on both routes. A missing
 * optional source never becomes a verified result or a question for the owner. */
export function monthlyProgress(report: Weekly, ready: boolean) {
  const { monthly, today, status, forecast, fiveDay } = report;
  const checks = status?.checks ?? [];
  const passed = (id: string) => checks.some((c) => c.id === id && c.state === "pass" && c.measuredOn === today);
  const open = (id: string) => checks.find((c) => c.id === id && c.state === "open" && c.measuredOn === today);
  const history = bankHistory(report);
  const previous = new Date(`${today.slice(0, 7)}-01T00:00:00Z`);
  previous.setUTCDate(0);
  const imported = Number.isFinite(previous.getTime()) && monthly?.month === previous.toISOString().slice(0, 7);
  const reconciled = history.complete && imported;
  const cards = monthly?.cards;
  const cardReviews = report.automatic?.filter(
    (row) =>
      row.kind === "card" &&
      row.balance.asOf === today &&
      row.balance.source &&
      Number.isSafeInteger(row.balance.value) &&
      row.payment.asOf === today &&
      row.payment.source &&
      (row.payment.value === "Covered" || row.payment.value === "No action"),
  );
  const covered =
    cards !== undefined &&
    validCount(cards) &&
    cards > 0 &&
    cards === cardReviews?.length &&
    new Set(cardReviews.map((row) => row.provider)).size === cards;
  const minimums = monthly?.minimums;
  const budget = monthly?.budget;
  const over =
    reconciled && budget && validCount(budget.categories) && validCount(budget.over) && budget.over <= budget.categories
      ? budget.over
      : undefined;
  const forecastKnown = passed("forecast-run") && Number.isFinite(forecast.investToday) && !report.holds.length;
  const dated = (date: string) => {
    const parsed = new Date(`${date}T00:00:00Z`);
    return date <= today && Number.isFinite(parsed.getTime()) && parsed.toISOString().slice(0, 10) === date;
  };
  const investments =
    forecastKnown &&
    passed("strategy-run") &&
    fiveDay.allVerified &&
    fiveDay.rows.length > 0 &&
    fiveDay.rows.every((row) => {
      // The engine can append a count to a verified order date.
      const orders = row.orders.replace(/ \(\d+ open orders?\)$/, "");
      return (
        verified({ ...row, orders }, today) &&
        dated(row.holdings) &&
        dated(row.balance) &&
        (orders === "not applicable" || dated(orders))
      );
    });
  const results: Results = {
    Import: !imported
      ? ["On hold", "Last month’s import is unconfirmed."]
      : history.complete
        ? ["Verified", history.hint]
        : ["On hold", history.hint],
    Statements:
      cards === 0
        ? ["Not applicable", "No cards configured."]
        : !report.actions.stale && report.actions.asOf === today && covered && passed("card-sign")
          ? [
              "Verified",
              "Current balances and payment review checked. Past closing targets and posted payments are unconfirmed.",
            ]
          : ["On hold", "Current card balances or payment decisions are missing."],
    "Bank minimums":
      !minimums ||
      ![minimums.total, minimums.verified, minimums.below].every(validCount) ||
      minimums.verified > minimums.total ||
      minimums.below > minimums.verified
        ? ["On hold", "Account targets are unavailable."]
        : minimums.total === 0
          ? ["Not applicable", "No chequing target configured."]
          : minimums.below
            ? ["On hold", `${minimums.below} below target today. Weekly checks funding.`]
            : minimums.total !== minimums.verified
              ? ["On hold", `${minimums.verified} of ${minimums.total} current balances verified.`]
              : ["Verified", "Today’s balances meet their targets. Monthly fees are unconfirmed."],
    "Rent charges":
      monthly?.rentByCard === false
        ? ["Not applicable", "No rent card rule configured."]
        : ["Unverified", "Actual rent counts by card are unavailable."],
    "Credit scores": ["Unverified", "No current bureau score history."],
    "Cash sweep": investments
      ? ["Verified", "Forecast limit and investment records checked. No transfer made."]
      : ["On hold", "Forecast limit, investment dates or holds need a fresh check."],
    "Cash back":
      cards === 0
        ? ["Not applicable", "No cards configured."]
        : ["Unverified", "Reward estimates do not show the balance available to redeem."],
    Budget:
      over === undefined
        ? ["On hold", "Last month’s spending comparison is unavailable."]
        : budget?.categories === 0
          ? ["Not applicable", "No category limits configured."]
          : over
            ? ["Verified", `${over} ${over === 1 ? "category was" : "categories were"} over budget last month.`]
            : ["Verified", "Last month’s categories stayed within budget."],
  };
  const categories = Number(open("category-decisions")?.value);
  const groups = open("data-check-items")?.items?.filter((item) => item.kind === "transfer-pair").length;
  const decisions: { label: string; href: string }[] = [];
  if (validCount(categories) && categories > 0)
    decisions.push({ label: `${categories} category decision${categories === 1 ? "" : "s"}`, href: "#/fixcategories" });
  if (groups)
    decisions.push({
      label: `${groups} account group${groups === 1 ? "" : "s"} with transfers`,
      href: "#/fixcategories?group=transfers-to-check",
    });
  const count = (state: Result[0]) => topics.filter((topic) => results[topic][0] === state).length;
  const blocked = count("On hold");
  const unavailable = count("Unverified");
  const summary = [
    `${count("Verified")} verified`,
    blocked && `${blocked} on hold`,
    unavailable && `${unavailable} unverified`,
    count("Not applicable") && `${count("Not applicable")} not applicable`,
    over && `${over} over budget`,
  ]
    .filter(Boolean)
    .join(" · ");
  return { results, decisions, summary, complete: ready && !blocked && !decisions.length };
}
