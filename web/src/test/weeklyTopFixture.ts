import type { CheckState, SyncCheck, Weekly as WeeklyData } from "../types";

/** One synthetic check. Names and numbers are made up; nothing here is a user's data. */
export function check(id: string, group: string, state: CheckState, extra: Partial<SyncCheck> = {}): SyncCheck {
  return {
    id,
    group,
    label: extra.label ?? `Synthetic check ${id.replace(/[^a-z0-9]/gi, " ")}`,
    state,
    value: state === "pass" ? "0" : "5",
    target: "0",
    measuredOn: "2026-01-04",
    why: "",
    next: { text: `Fix ${id}.`, who: "you" },
    link: null,
    baseline: null,
    ...extra,
  };
}

/** A synthetic report of real size: 32 checks in 7 groups, 30 of them passing, 2 open. */
export function bigChecks(): SyncCheck[] {
  const out: SyncCheck[] = [];
  const banks = ["Alpha Bank", "Beta Credit", "Gamma Trust", "Delta Card", "Epsilon Pay", "Zeta Broker"];
  banks.forEach((name, i) => {
    out.push(
      check(`download-b${i}`, "Downloads", "pass", {
        label: `${name}: newest row or saved file within 35 days`,
        measuredOn: "2026-01-04",
      }),
    );
    out.push(
      check(`balance-b${i}`, "Downloads", "pass", {
        label: `${name}: live balance`,
        measuredOn: i === 0 ? "2026-01-03" : "2026-01-04",
      }),
    );
  });
  for (let i = 0; i < 5; i++) out.push(check(`mw${i}`, "MoneyWiz", "pass", { measuredOn: "2026-01-02" }));
  for (let i = 0; i < 4; i++) out.push(check(`inv${i}`, "Investments", "pass"));
  for (let i = 0; i < 3; i++) out.push(check(`fc${i}`, "Forecast", "pass"));
  for (let i = 0; i < 3; i++) out.push(check(`data${i}`, "Data", "pass", { measuredOn: "2026-01-01" }));
  out.push(check("tasks0", "Tasks", "pass"), check("tasks1", "Tasks", "pass"));
  out.push(check("access0", "Access", "pass"));
  out.push(
    check("category-decisions", "MoneyWiz", "open", {
      label: "Rows needing a category decision",
      value: "12",
      why: "12 items need a category decision",
      next: { text: "Decide the categories.", who: "you" },
      link: "/#/fixcategories",
    }),
  );
  out.push(
    check("data-check-items", "Data", "open", {
      label: "Statistics check items needing a decision",
      why: "5 pairs, total gap $120.00; Pair A: 2 rows; Pair B: 3 rows",
      next: { text: "Look at each pair.", who: "agent" },
    }),
  );
  return out;
}

export function weeklyData(checks: SyncCheck[], over: Partial<WeeklyData> = {}): WeeklyData {
  const passed = checks.filter((c) => c.state === "pass").length;
  const finished = checks.length > 0 && passed === checks.length;
  return {
    user: { name: "alex", display: "Alex", province: "ON" },
    today: "2026-01-04",
    week: "2026-01-04",
    weeks: ["2026-01-04"],
    live: true,
    numbersAsOf: "2026-01-04",
    status: {
      overall: {
        finished,
        passed,
        total: checks.length,
        line: finished
          ? "Weekly sync: finished"
          : `Weekly sync: not finished, ${passed} of ${checks.length} checks pass`,
        style: finished ? "finished" : "warning",
      },
      baselineOn: null,
      checks,
    },
    notes: { today: [], restOfWeek: [], changed: [], improvements: [], checked: [], asks: [] },
    actions: { asOf: "2026-01-04", stale: false, rows: [] },
    holds: [],
    calendar: [],
    forecast: { rows: [], low: null, floor: null, accuracy: null },
    netTotal: null,
    cards: null,
    tasks: [],
    moneywiz: {},
    transfers: { rows: [] },
    pastBaseline: null,
    budgets: { rows: [] },
    fiveDay: { allVerified: true, rows: [] },
    ...over,
  } as WeeklyData;
}

/** A fully dated weekly decision for tests of the released report. */
export function readyReport(data = weeklyData([check("card-sign", "Downloads", "pass")])): WeeklyData {
  return {
    ...data,
    actions: {
      ...data.actions,
      asOf: data.today,
      stale: false,
      payments: [{ status: "No action", subject: "Test bill", evidence: "Checked", next: "Covered", asOf: data.today }],
    },
    status: weeklyData([check("card-sign", "Downloads", "pass", { measuredOn: data.today })]).status,
  };
}
