import type { CheckState, SyncCheck, Weekly as WeeklyData } from "../types";

/** A synthetic weekly report of real size: 32 checks (30 pass), many accounts, holds and steps. */
export function check(id: string, state: CheckState, extra: Partial<SyncCheck> = {}): SyncCheck {
  return {
    id,
    label: `Check ${id}`,
    state,
    value: state === "pass" ? "ok" : "not yet",
    target: "ok",
    why: state === "pass" ? "" : "Not done yet.",
    next: { text: "Run the sync", who: "agent" },
    ...extra,
  } as SyncCheck;
}

const day = (n: number) => {
  const d = new Date(Date.UTC(2026, 11, 22 + n));
  return d.toISOString().slice(0, 10);
};

export function bigReport(over: Partial<WeeklyData> = {}): WeeklyData {
  const checks = [
    ...Array.from({ length: 30 }, (_, i) => check(`p${i}`, "pass")),
    check("o1", "open"),
    check("o2", "blocked"),
  ];
  return {
    user: { name: "alex", display: "Alex", province: "ON" },
    today: "2026-12-22",
    week: "2026-12-20",
    weeks: ["2026-12-20"],
    live: true,
    numbersAsOf: "2026-12-22",
    status: {
      overall: {
        finished: false,
        passed: 30,
        total: 32,
        line: "Weekly sync: not finished, 30 of 32 checks pass",
        style: "warning",
      },
      baselineOn: null,
      checks,
    },
    notes: {
      today: [],
      restOfWeek: [],
      changed: [],
      improvements: [],
      checked: Array.from({ length: 12 }, (_, i) => `Checked item ${i + 1} against the bank.`),
      asks: [{ title: "Sign in to the CANARYBANK site", steps: ["Open the site.", "Sign in.", "Tell Claude."] }],
    },
    actions: { asOf: "2026-12-22", stale: false, rows: [] },
    holds: [
      { title: "Hold A", text: "First sentence of A. Second sentence of A explains the whole long reason." },
      { title: "Hold B", text: "Only one sentence for B." },
    ],
    calendar: Array.from({ length: 6 }, (_, i) => ({
      by: day(i * 5 + 1),
      title: `Step ${i + 1}`,
      action: `Do thing ${i + 1}`,
      why: `Why ${i + 1}.`,
      planB: `Plan B ${i + 1}.`,
      done: false,
    })),
    forecast: {
      rows: Array.from({ length: 12 }, (_, i) => ({
        month: `2027-${String(i + 1).padStart(2, "0")}`,
        paycheques: 2,
        income: 5000,
        expenses: 4000,
        net: 900 + i * 40,
        start: 10000,
        toInvest: 300 + i * 20,
        end: 10000 + i * 1000,
      })),
      investToday: 1200,
      total: 4000,
      by: "2027-06",
      low: { month: "2027-01", end: 10000 },
      floor: 5000,
      accuracy: null,
    },
    netTotal: null,
    cards: {
      gross: 900,
      net: 700,
      cardFees: 100,
      serviceFees: 50,
      membershipFees: 50,
      routes: Array.from({ length: 9 }, (_, i) => ({
        category: `Cat ${i}`,
        card: `CANARY Card ${i % 3}`,
        amount: 100 + i,
        rate: 0.02,
      })),
      bankPaid: {},
    },
    tasks: Array.from({ length: 8 }, (_, i) => ({
      id: `t${i}`,
      title: `Task ${i}`,
      due: day(i + 3),
      notes: "",
      risk: i % 3 ? "read" : "settings",
      service: "",
      action: "",
    })),
    moneywiz: {
      accounts: 14,
      toAdd: 0,
      coverage: { percent: 99.9, since: "2026-12-01" },
      rows: Array.from({ length: 14 }, (_, i) => ({
        account: `Account ${i}`,
        moneywiz: `$${100 + i * 37}.00`,
        bank: `$${100 + i * 37}.00`,
        difference: "$0.00",
        off: false,
        lastDay: `2026-12-${20 - (i % 3)}`,
        note: "",
      })),
    },
    transfers: {
      rows: Array.from({ length: 7 }, (_, i) => ({
        kind: "move" as const,
        from: i % 2 ? "Chequing" : "Joint",
        to: `Savings ${i}`,
        amount: `$${500 + i * 250}`,
        by: day(i + 1),
        why: `Reason ${i} is short. And then a longer second sentence that explains it.`,
      })),
    },
    budgets: {
      headers: ["Budget", "Amount", "Rollover", "Check"],
      rows: Array.from({ length: 6 }, (_, i) => [
        `Budget ${i}`,
        `$${100 + i * 40}`,
        i % 2 ? "on" : "off",
        "counts every row",
      ]),
      summary: "6 of 6 budgets count every row of their categories.",
      notes: [],
    },
    pastBaseline: null,
    fiveDay: {
      allVerified: true,
      rows: Array.from({ length: 4 }, (_, i) => ({
        account: `Invest ${i}`,
        holdings: `2026-12-${21 - (i % 2)}`,
        balance: "2026-12-21",
        orders: "none",
        status: "Verified",
        cause: "",
      })),
    },
    ...over,
  } as WeeklyData;
}
