import { cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import type { NetWorthForecast, NetWorthMonth, Plan } from "../types";
import { Forecast } from "../views/Forecast";
import { biggestPart, missWords } from "../views/NetWorthForecast";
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

  it("leads with one sentence, the planning-numbers line, assumptions open and the table", () => {
    const { container } = show(synthetic());
    expect(screen.getByRole("heading", { name: "Net worth by month" })).toBeTruthy();
    expect(container.textContent).toMatch(/we expect your net worth to be about\s*\$62,800/);
    expect(container.textContent).toContain("planning numbers, not predictions of the market");
    const details = container.querySelector("details.assumptions") as HTMLDetailsElement;
    expect(details.open).toBe(true);
    expect(within(details).getByText("Stocks grow")).toBeTruthy();
    expect(within(details).getByRole("link", { name: "Source" }).getAttribute("href")).toBe(
      "https://example.test/source",
    );
    const heads = [...container.querySelectorAll("thead")].map((t) => t.textContent);
    expect(heads.some((h) => /MonthTo investPayrollGrowthCashInvestmentsCryptoDebtsNet worthRange/.test(h ?? ""))).toBe(
      true,
    );
    // Net worth comes before the old balance table.
    const html = container.innerHTML;
    expect(html.indexOf("Net worth by month")).toBeLessThan(html.indexOf("Balance forecast"));
  });

  it("no-net-total: says why, shows no chart or table", () => {
    const { container } = show(synthetic({ status: "no-net-total", months: [] }));
    expect(container.textContent).toContain("there is no net total to start from");
    expect(container.querySelector("figure[aria-label^='Net worth']")).toBeNull();
    expect(screen.getByText("Balance forecast")).toBeTruthy();
  });

  it("no range: names the reason and prints no range", () => {
    const months = synthetic().months.map((m) => ({ ...m, low: null, high: null }));
    const nw = synthetic({ months });
    if (nw.learning) nw.learning.origins = 4;
    const { container } = show(nw);
    expect(container.textContent).toContain("No range yet");
    expect(container.textContent).toContain("there are 4 so far");
    expect(container.textContent).not.toContain("80 % range: 8 times in 10");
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
    expect(container.textContent).toMatch(/held\s*0\s*of\s*1/);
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
});
