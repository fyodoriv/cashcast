import type { Weekly } from "../types";
import { check } from "./weeklyTopFixture";

/** Current cash and budget checks, with optional score and reward data unavailable. */
export function monthlyFacts(report: Weekly) {
  const asOf = report.today;
  report.status?.checks.push(
    check("forecast-run", "Forecast", "pass", { measuredOn: asOf }),
    check("strategy-run", "Investments", "pass", { measuredOn: asOf }),
  );
  report.monthly = {
    month: "2025-12",
    cards: 1,
    rentByCard: false,
    minimums: { total: 1, verified: 1, below: 0 },
    budget: { categories: 3, over: 0 },
  };
  const absent = { value: null, reason: "Unknown", asOf: null, source: null };
  report.automatic = [
    {
      provider: "td",
      kind: "card",
      balance: { value: 1250, source: "Bank site and download", asOf, reason: null },
      payment: { value: "No action", source: "Dated payment review", asOf, reason: null },
      scheduled: absent,
      funding: absent,
    },
  ];
  report.forecast.investToday = 0;
  report.fiveDay = {
    allVerified: true,
    rows: [{ account: "Synthetic", holdings: asOf, balance: asOf, orders: asOf, status: "Verified", cause: "" }],
  };
  return report;
}
