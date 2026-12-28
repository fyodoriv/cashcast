import { cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import type { NetWorthForecast, NetWorthMonth, Plan } from "../types";
import { Forecast } from "../views/Forecast";
import {
  assumptionRange,
  assumptionValue,
  biggestPart,
  debtCell,
  debtText,
  missWords,
  plainWhere,
} from "../views/NetWorthForecast";
import fixture from "./fixture.json";

globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;

afterEach(cleanup);

const base = fixture.plan as unknown as Plan;

// Synthetic numbers only.
const month = (m: string, i: number, over: Partial<NetWorthMonth> = {}): NetWorthMonth => ({
  month: m,
  cash: 10000,
  toInvest: 500,
  toInvestNote: null,
  payroll: 300,
  growth: 100 + i,
  investments: 50000 + i * 900,
  crypto: 2000,
  debts: 1000,
  netWorth: 61000 + i * 900,
  low: 59000 + i * 800,
  high: 63000 + i * 1000,
  doNothing: 60500 + i * 100,
  realNetWorth: 60000 + i * 800,
  ...over,
});

const synthetic = (over: Partial<NetWorthForecast> = {}): NetWorthForecast => ({
  asOf: "2030-01-15",
  status: "ok",
  warnings: [],
  start: { cash: 10000, investments: 50000, crypto: 2000, debts: 1000, netWorth: 61000 },
  months: ["2030-01", "2030-02", "2030-03"].map((m, i) => month(m, i)),
  assumptions: [
    {
      id: "pag-equity",
      label: "Stocks grow",
      value: 0.065,
      low: 0.045,
      high: 0.085,
      unit: "per_year",
      source: "https://example.test/source",
      asOf: "2030-01-01",
      confidence: "verified",
      changeWhere: "knowledge/invest_evidence.toml, id pag-equity",
    },
    {
      id: "equity-share",
      label: "Share of investments in stocks",
      value: 0.8,
      low: 0.8,
      high: 0.8,
      unit: "ratio",
      source: "",
      asOf: "",
      confidence: "heuristic",
      changeWhere: "goals.risk in your profile.toml",
    },
    {
      id: "payroll-contributions",
      label: "Payroll contributions a month",
      value: 250,
      low: 0,
      high: 400,
      unit: "per_month",
      source: null,
      asOf: null,
      confidence: "estimate",
      changeWhere: "payroll_contribution_month in your cashcast.toml",
    },
    {
      id: "crypto-growth",
      label: "Crypto grows",
      value: 0,
      low: null,
      high: null,
      unit: "per_year",
      source: null,
      asOf: null,
      confidence: "heuristic",
      changeWhere: null,
    },
  ],
  learning: {
    mode: "auto",
    champion: "trailing-12 median",
    since: "2030-01-01",
    intervalScale: 1,
    origins: 11,
    matured: 2,
    scores: [],
    policy: { loop: 0.2, neverSwitch: 0.22, naive: 0.3 },
    lastDecision: { date: "2030-01-01", action: "kept", why: "The challenger was not 1 point better." },
    history: [],
    misses: [
      {
        made: "2029-11-15",
        month: "2029-12",
        forecast: 60000,
        actual: 58000,
        low: 59000,
        high: 62000,
        inside: false,
        byPart: { cash: 300, investments: 1500, crypto: 100, debts: 0 },
      },
    ],
    advice: null,
  },
  ...over,
});

const show = (nw: NetWorthForecast | undefined) =>
  render(<Forecast plan={{ ...base, netWorthForecast: nw } as Plan} />);

describe("net worth by month", () => {
  it("is absent: the page looks as it did", () => {
    show(undefined);
    expect(screen.queryByText("Net worth by month")).toBeNull();
    expect(screen.getByText("Balance forecast")).toBeTruthy();
  });

  it("keeps the cash decision first and reveals assumptions and sources on request", () => {
    const { container } = show(synthetic());
    expect(screen.getByRole("heading", { name: "Net worth by month" })).toBeTruthy();
    expect(container.textContent).toMatch(/we expect your net worth to be about\s*\$62,800/);
    expect(container.textContent).toContain("planning numbers, not predictions of the market");
    const details = container.querySelector("details.assumptions") as HTMLDetailsElement;
    expect(details.open).toBe(false);
    details.querySelector("summary")?.click();
    expect(details.open).toBe(true);
    expect(within(details).getByText("Stocks grow")).toBeTruthy();
    expect(within(details).getByRole("link", { name: "Source" }).getAttribute("href")).toBe(
      "https://example.test/source",
    );
    const heads = [...container.querySelectorAll("thead")].map((t) => t.textContent);
    expect(heads.some((h) => /MonthTo investPayrollGrowthCashInvestmentsCryptoDebtsNet worthRange/.test(h ?? ""))).toBe(
      true,
    );
    expect([...container.querySelectorAll("h2")].map((h) => h.textContent)).toEqual([
      "Balance forecast",
      "Net worth by month",
    ]);
  });

  it("no-net-total: start is null, says why, shows no chart or table", () => {
    const warn = "No net total yet: record your balances so the projection has a start.";
    const { container } = show(synthetic({ status: "no-net-total", start: null, months: [], warnings: [warn] }));
    expect(container.textContent).toContain("there is no net total to start from");
    expect(container.textContent).toContain(warn);
    expect(container.querySelector("figure[aria-label^='Net worth']")).toBeNull();
    expect(screen.getByText("Balance forecast")).toBeTruthy();
  });

  it("no range: shows the reason from the engine and prints no range", () => {
    const months = synthetic().months.map((m) => ({ ...m, low: null, high: null }));
    const reason = "No range yet: it needs at least 6 past forecasts to learn from, and there are 4.";
    const { container } = show(synthetic({ months, warnings: [reason] }));
    expect(container.textContent).toContain(reason);
    expect(container.textContent).toContain("There is no range yet, so no band is shown");
    expect(container.textContent).not.toContain("inside a range of");
  });

  it("the range text is not a guarantee and makes no 8 in 10 claim", () => {
    const { container } = show(synthetic());
    const text = container.textContent ?? "";
    expect(text).toContain("past forecast misses and market swings. It is not a guarantee.");
    expect(text).not.toMatch(/8 times in 10|8 in 10|80 % range/);
    expect(text).toContain("Amounts are nominal and before tax");
  });

  it("formats each assumption by its unit", () => {
    const a = synthetic().assumptions;
    expect(assumptionValue(a[0])).toBe("6.5 % a year");
    expect(assumptionRange(a[0])).toBe("4.5 to 8.5 % a year");
    expect(assumptionValue(a[1])).toBe("80 %");
    expect(assumptionRange(a[1])).toBe("One value");
    expect(assumptionValue(a[2])).toBe("$250");
    expect(assumptionRange(a[2])).toBe("$0 to $400");
    expect(assumptionValue({ ...a[0], value: 0.0019, low: 0.0019, high: 0.0019 })).toBe("0.19 % a year");
  });

  it("shows no assumption id and no bare config key", () => {
    const { container } = show(synthetic());
    const text = container.textContent ?? "";
    for (const bad of [
      "pag-equity",
      "equity-share",
      "payroll-contributions",
      "goals.risk",
      "payroll_contribution_month",
    ]) {
      expect(text, bad).not.toContain(bad);
    }
    expect(plainWhere("knowledge/invest_evidence.toml in your own folder, id pag-equity")).toBe(
      "Your knowledge/invest_evidence.toml in your own folder",
    );
    expect(plainWhere("goals.risk in your profile.toml")).toBe("Your profile.toml");
    expect(plainWhere("not changeable yet")).toBe("Not changeable yet");
    expect(plainWhere(null)).toBe("Not changeable yet");
  });

  it("a card credit is owed to you, never a negative dollar amount", () => {
    expect(debtText(-785)).toBe("$785 owed to you");
    expect(debtText(1000)).toBe("$1,000");
    const nw = synthetic();
    nw.months[0].debts = -785;
    const { container } = show(nw);
    expect(container.textContent).toContain("$785 owed to you");
    expect(container.textContent).not.toMatch(/-\$785|\$-785/);
  });

  it("no-forecast: the cash forecast is blocked and its reason shows", () => {
    const warn = "No forecast months, so there is nothing to project.";
    const { container } = show(synthetic({ status: "no-forecast", months: [], warnings: [warn] }));
    expect(container.textContent).toContain("the cash forecast is blocked");
    expect(container.textContent).toMatch(/Where you start today: net worth\s*\$61,000/);
    expect(container.textContent).toContain(warn);
    expect(container.querySelector("figure[aria-label^='Net worth']")).toBeNull();
  });

  it("shows every warning the engine can send, and no empty one", () => {
    const warnings = [
      "The forecast opens with 40000 cash but your net total counts 39000: the cash rows use the forecast, the start uses the net total.",
      "Not in this forecast: other things you own or owe, worth $900 today.",
      "Payroll contributions are not counted, so the forecast may be low.",
      "No range yet: it needs at least 6 past forecasts to learn from, and there are 0.",
      "",
    ];
    const { container } = show(synthetic({ warnings }));
    for (const w of warnings.filter(Boolean)) expect(container.textContent, w).toContain(w);
    expect(container.querySelectorAll(".networth .banner").length).toBe(4);
  });

  it("shows the engine's debts note instead of the number, in the table and at the start", () => {
    const nw = synthetic();
    nw.months[0].debts = -785.07;
    nw.months[0].debtsNote = "$785.07 owed to you";
    expect(debtCell("$785.07 owed to you", -785.07)).toBe("$785.07 owed to you");
    expect(debtCell(null, 1000)).toBe("$1,000");
    const a = show(nw);
    expect(a.container.textContent).toContain("$785.07 owed to you");
    expect(a.container.textContent).not.toMatch(/-\$785|\$-785/);
    cleanup();
    const b = show(
      synthetic({
        status: "no-forecast",
        months: [],
        start: { cash: 0, investments: 0, crypto: 0, netWorth: 0, debts: -785.07, debtsNote: "$785.07 owed to you" },
      }),
    );
    expect(b.container.textContent).toContain("debts $785.07 owed to you");
  });

  it("shows the range note beside the range and the do-nothing note beside its line", () => {
    const { container } = show(
      synthetic({ rangeNote: "Range note from the engine.", doNothingNote: "Do-nothing note from the engine." }),
    );
    const lead = container.querySelector(".networth .lead:not(.assumptions .lead)") as HTMLElement;
    expect(lead.textContent).toMatch(/inside a range of \$60,600 to \$65,000\.\s*Range note from the engine\./);
    expect(lead.textContent).toContain("Do-nothing note from the engine.");
    expect(container.querySelector(".networth .legend")?.textContent).toContain("Do-nothing note from the engine.");
  });

  it("shows a fund fee and a flat exchange rate as plain rows, and estimate as estimate", () => {
    const nw = synthetic();
    nw.assumptions.push(
      {
        id: "etf-mers",
        label: "Fund fee a year (taken from stocks and bonds)",
        value: 0.0019,
        low: 0.0019,
        high: 0.0019,
        unit: "per_year",
        source: "https://example.test/fee",
        asOf: "2026-10-19",
        confidence: "verified",
        changeWhere: 'Your own facts file (knowledge/invest_evidence.toml), entry "Fund fees"',
      },
      {
        id: "fx-flat",
        label: "The US dollar rate is held flat (no currency change is projected)",
        value: 0,
        low: 0,
        high: 0,
        unit: "per_year",
        source: "",
        asOf: "",
        confidence: "heuristic",
        changeWhere: "Not changeable yet",
      },
    );
    const { container } = show(nw);
    const text = container.textContent ?? "";
    expect(text).toContain(
      'Fund fee a year (taken from stocks and bonds)Change it: Your own facts file (knowledge/invest_evidence.toml), entry "Fund fees"0.19 % a year',
    );
    expect(text).toContain(
      "The US dollar rate is held flat (no currency change is projected)Change it: Not changeable yet0 % a year",
    );
    expect(text).toContain('Your own facts file (knowledge/invest_evidence.toml), entry "Fund fees"');
    expect(text).toContain("$250$0 to $400No sourceestimate");
    expect(text).not.toContain("Estimate");
  });

  it("learning null: the page still shows net worth and assumptions", () => {
    const { container } = show(synthetic({ learning: null }));
    expect(container.textContent).toContain("we expect your net worth");
    expect(container.querySelector(".learning")).toBeNull();
  });

  it("0 matured: says when the first prediction is scored", () => {
    const nw = synthetic();
    if (nw.learning) {
      nw.learning.matured = 0;
      nw.learning.misses = [];
    }
    const { container } = show(nw);
    expect(container.textContent).toMatch(/No prediction has been scored yet/);
    expect(container.textContent).toMatch(/after Jan 2030\s*ends/);
  });

  it("a rollback is stated in words", () => {
    const nw = synthetic();
    if (nw.learning) {
      nw.learning.lastDecision = { date: "2030-02-01", action: "rolled back", why: "It did worse for 3 months." };
      nw.learning.history = [{ date: "2030-02-01", action: "rolled back", from: "b", to: "a", why: "worse" }];
    }
    const { container } = show(nw);
    expect(container.textContent).toContain("went back to its earlier method");
    expect(container.textContent).toContain("It did worse for 3 months.");
  });

  it("shows what was most wrong, and the policy line beside never switch", () => {
    const { container } = show(synthetic());
    expect(container.textContent).toMatch(/investments: forecast \$1,500 too high/);
    expect(container.textContent).toContain("never switching");
    expect(container.textContent).toContain("22.0%");
    expect(container.textContent).toMatch(/range held\s*0\s*of\s*1/);
    expect(container.textContent).toContain("No, outside");
  });

  it("says which way a miss went, for every part, in both directions", () => {
    expect(missWords("cash", 300)).toBe("cash: forecast $300 too high");
    expect(missWords("cash", -300)).toBe("cash: forecast $300 too low");
    expect(missWords("crypto", -100)).toBe("crypto: forecast $100 too low");
    expect(missWords("debts", 400)).toBe("debts: forecast had $400 too much debt");
    expect(missWords("debts", -400)).toBe("debts: forecast had $400 too little debt");
  });

  it("states what to invest, and totals the months", () => {
    const { container } = show(synthetic());
    expect(container.textContent).toMatch(
      /expected to invest\s*\$1,500\s*from cash, and\s*\$900\s*more through payroll/,
    );
    expect(container.textContent).toMatch(/Next month to invest:\s*Jan 2030\s*\(\$500\)/);
    const total = container.querySelector("tr.total") as HTMLElement;
    expect(total.textContent).toMatch(/Total\$1,500\$900\$/);
  });

  it("leaves payroll out of the sentence when it is 0, and says so when nothing is invested", () => {
    const zero = synthetic();
    zero.months = zero.months.map((m) => ({ ...m, payroll: 0 }));
    const a = show(zero);
    expect(a.container.textContent).not.toContain("through payroll");
    cleanup();
    const none = synthetic();
    none.months = none.months.map((m) => ({ ...m, toInvest: 0 }));
    const b = show(none);
    expect(b.container.textContent).toContain("No investing from cash is forecast");
  });

  it("shows the planning-numbers line once", () => {
    const { container } = show(synthetic());
    expect(container.textContent?.split("planning numbers, not predictions of the market").length).toBe(2);
  });

  it("finds the biggest part", () => {
    expect(biggestPart(synthetic().learning?.misses[0] as never).part).toBe("investments");
  });

  it("keeps the keyboard path: scroll regions focus, summary is a real control", () => {
    const { container } = show(synthetic());
    for (const w of container.querySelectorAll(".table-wrap")) expect((w as HTMLElement).tabIndex).toBe(0);
    expect(container.querySelector("details.assumptions > summary")).toBeTruthy();
  });

  describe("method scores", () => {
    const scores = [
      { method: "trailing-12 median", monthEndWape: 0.124, netWape: 0.3, coverage80: 0.8, role: "champion" },
      { method: "same month last year", monthEndWape: 0.061, netWape: 0.2, coverage80: null, role: "challenger" },
      { method: "my new method", monthEndWape: null, netWape: null, coverage80: 0.5, role: "challenger" },
      { method: "trailing-12 average", monthEndWape: 0.09, netWape: 0.25, coverage80: 0.7, role: "challenger" },
    ];
    const withScores = (over: Partial<NonNullable<NetWorthForecast["learning"]>> = {}) => {
      const nw = synthetic();
      if (nw.learning) Object.assign(nw.learning, { scores, ...over });
      return nw;
    };
    const rowsOf = (c: HTMLElement) =>
      [...c.querySelectorAll(".learning tbody")]
        .find(
          (t) => /Month-end|miss/i.test(t.closest("table")?.textContent ?? "") && t.textContent?.includes("(in use)"),
        )
        ?.querySelectorAll("tr") ?? [];

    it("sorts by month-end miss, smallest first, nulls last, in whole percents with plain names", () => {
      const { container } = show(withScores());
      const rows = [...rowsOf(container)].map((r) => [...r.querySelectorAll("td")].map((d) => d.textContent));
      expect(rows).toEqual([
        ["Same month last year", "6%", "20%", "—"],
        ["Average of the last 12 months", "9%", "25%", "70%"],
        ["Median of the last 12 months (in use)", "12%", "30%", "80%"],
        ["my new method", "—", "—", "50%"],
      ]);
      const heads = [...container.querySelectorAll(".learning th")].map((t) => t.textContent);
      expect(heads).toEqual(expect.arrayContaining(["Month-end miss", "Net miss", "In range"]));
    });

    it("marks only the method in use", () => {
      const { container } = show(withScores());
      expect(container.querySelector(".learning")?.textContent?.match(/\(in use\)/g)).toHaveLength(1);
    });

    it("says where the scores come from and calls under 12 a small sample", () => {
      const { container } = show(withScores({ origins: 11 }));
      expect(container.textContent).toContain("These scores come from 11 past forecasts.");
      expect(container.textContent).toContain("small sample");
      const big = show(withScores({ origins: 12 }));
      expect(big.container.textContent).toContain("These scores come from 12 past forecasts.");
      expect(big.container.textContent).not.toContain("small sample");
    });

    it("shows no table and no sentence when there are no scores", () => {
      const { container } = show(withScores({ scores: [] }));
      expect(container.textContent).not.toContain("These scores come from");
      expect(container.textContent).not.toContain("Month-end miss");
    });

    it("auto mode: the switching line stands and there is no advice", () => {
      const nw = withScores();
      const { container } = show(nw);
      const t = container.querySelector(".learning")?.textContent ?? "";
      expect(t).toContain("the forecast may switch method on its own");
      expect(t).not.toContain("never switches");
      expect(t).not.toContain("Advice only");
    });

    it("manual mode: no switching claim, and the engine's advice shows with plain names", () => {
      const advice =
        "Advice only, because method is set by you: the loop would switch from trailing-12 median to same month last year. Month-end miss fell from 12% to 6%.";
      const nw = withScores({ mode: "trailing-12 median", advice, lastDecision: null });
      const { container } = show(nw);
      const t = container.querySelector(".learning")?.textContent ?? "";
      expect(t).toContain("you chose it; it never switches");
      expect(t).toContain("You chose this method, so the forecast never switches.");
      expect(t).not.toContain("until the evidence is strong enough to switch");
      expect(t).not.toContain("may switch method on its own");
      expect(t).toContain(
        "the loop would switch from Median of the last 12 months to Same month last year. Month-end miss fell from 12% to 6%.",
      );
      expect(t).not.toContain("trailing-12 median");
    });

    it("manual mode without advice shows no advice line", () => {
      const { container } = show(withScores({ mode: "trailing-12 median", advice: null, lastDecision: null }));
      expect(container.querySelector(".learning")?.textContent).not.toContain("Advice only");
    });
  });
});
