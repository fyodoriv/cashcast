import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { money, monthLabel } from "../format";
import type { Plan } from "../types";
import { Forecast } from "../views/Forecast";
import { PlanAhead, applyWhatIf } from "../views/PlanAhead";
import fixture from "./fixture.json";

globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;

afterEach(cleanup);

const base = fixture.plan as unknown as Plan;
const forecast = base.forecast.slice(0, 2).map((row) => ({
  ...row,
  income: 500,
  expenses: 400,
  net: 100,
  start: 600,
  end: 600,
  toInvest: 100,
}));
const plan = {
  ...base,
  tasks: [],
  forecast,
  headline: { ...base.headline, forecastFloor: 600, investmentFloor: undefined, investToday: 25, canInvest: 200 },
};
const cost = { oneOffMonth: forecast[0].month, oneOff: 150, spendingChange: 0 };

describe("Scenario allocation", () => {
  it.each([
    ["lower spending", { ...cost, oneOff: 0, spendingChange: -0.1 }, [140, 140]],
    ["early cost", cost, [0, 50]],
    ["later cost", { ...cost, oneOffMonth: forecast[1].month }, [50, 0]],
    ["unfunded cost", { ...cost, oneOff: 220 }, [0, 0]],
    ["one time income", { ...cost, oneOff: -50 }, [150, 100]],
  ] as const)("reconciles each month and the total for %s", (_, change, amounts) => {
    const result = applyWhatIf(forecast, change);
    expect(result.months.map((m) => m.toInvest)).toEqual(amounts);
    expect(result.canInvest).toBe(amounts[0] + amounts[1]);
  });

  it("shows only money available after later bills on both chart lines", () => {
    render(<PlanAhead plan={plan} />);
    fireEvent.change(screen.getByLabelText("one-off month"), { target: { value: forecast[1].month } });
    fireEvent.change(screen.getByLabelText("one-off cost"), { target: { value: "150" } });
    const chart = screen.getByRole("slider", { name: /Cumulative room/ });
    fireEvent.focus(chart);
    expect(screen.getByRole("tooltip").textContent).toContain("Room so far $50");
    expect(screen.getByRole("tooltip").textContent).toContain("Without the change $100");
    fireEvent.keyDown(chart, { key: "ArrowRight" });
    expect(screen.getByRole("tooltip").textContent).toContain("Room so far $50");
    expect(screen.getByRole("tooltip").textContent).toContain("Without the change $200");
  });

  const reserved = [
    { ...forecast[0], end: 800, toInvest: 0 },
    { ...forecast[1], end: 650, toInvest: 0 },
  ];
  it("releases previously reserved money when later costs fall, respecting protected cash", () => {
    const protectedPlan = { ...plan, forecast: reserved, headline: { ...plan.headline, investmentFloor: 650 } };
    const { container } = render(<PlanAhead plan={protectedPlan} />);
    fireEvent.change(screen.getByLabelText("one-off month"), { target: { value: forecast[1].month } });
    fireEvent.change(screen.getByLabelText("one-off cost"), { target: { value: "-100" } });
    expect([...container.querySelectorAll(".tl-invest b")].map((e) => e.textContent)).toEqual(["$100", "$0"]);
    expect(container.textContent).toMatch(/protected cash/i);
    expect(container.textContent).toContain("$650");
    fireEvent.focus(screen.getByRole("slider", { name: /Cumulative room/ }));
    expect(screen.getByRole("tooltip").textContent).toContain("Room so far $100");
    expect(screen.getByRole("tooltip").textContent).toContain("Without the change $0");
  });

  it("dates the gap when cash actually runs short and keeps each negative amount", () => {
    const result = applyWhatIf(reserved, cost, 650);
    expect(result.firstShortfall).toBe(forecast[1].month);
    expect(result.months.map((m) => m.headroom)).toEqual([0, -150]);
    const both = applyWhatIf(reserved, { ...cost, oneOff: 200 }, 650);
    expect(both.months.map((m) => m.headroom)).toEqual([-50, -200]);
  });

  it("keeps today fixed, shows the early deficit and defers investing until it is covered", () => {
    const { container } = render(<PlanAhead plan={plan} />);
    fireEvent.change(screen.getByLabelText("one-off cost"), { target: { value: "150" } });
    expect([...container.querySelectorAll(".tl-invest b")].map((e) => e.textContent)).toEqual(["$0", "$50"]);
    expect(screen.getByRole("status").textContent).toContain(monthLabel(forecast[0].month));
    expect(screen.getByRole("status").textContent).toContain("short");
    expect(screen.getByRole("status").textContent).toContain("$50");
    expect(screen.getByText(/Cash limit today/).textContent).toContain("$25");
    expect(container.querySelector('a[href="#/forecast"]')).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Reset/ }));
    expect([...container.querySelectorAll(".tl-invest b")].map((e) => e.textContent)).toEqual(["$100", "$100"]);
  });

  it("keeps unknown investment amounts unknown even when the scenario saves money", () => {
    const { container } = render(
      <PlanAhead plan={{ ...plan, headline: { ...plan.headline, investNote: "Missing input" } }} />,
    );
    fireEvent.change(screen.getByLabelText("monthly spending change"), { target: { value: "-10" } });
    expect(container.textContent).toContain("Missing input");
    expect(screen.getByRole("status").textContent).toContain("unknown");
    expect(container.querySelector(".tl-invest")?.textContent).toContain("unknown");
    expect(container.querySelector(".chart-box")).toBeNull();
  });
  it("keeps negative cash visible even if investment estimates are unavailable", () => {
    const { container } = render(
      <PlanAhead plan={{ ...plan, forecast: [{ ...forecast[0], toInvest: null, end: -20 }] }} />,
    );
    expect(container.textContent).toContain("below zero");
    expect(screen.getByRole("status").textContent).toContain("unknown");
  });

  it("rounds cumulative amounts once so the displayed dollars add up", () => {
    const { container } = render(
      <PlanAhead plan={{ ...plan, forecast: forecast.map((m) => ({ ...m, toInvest: 30.4 })) }} />,
    );
    expect([...container.querySelectorAll(".tl-invest b")].map((e) => e.textContent)).toEqual(["$30", "$31"]);
    expect(screen.getByRole("status").textContent).toContain("$61");
  });

  it("accounts for a baseline month already under the floor", () => {
    const { container } = render(
      <PlanAhead plan={{ ...plan, forecast: [{ ...forecast[0], toInvest: 0, end: 500 }] }} />,
    );
    fireEvent.change(screen.getByLabelText("monthly spending change"), { target: { value: "-10" } });
    expect(screen.getByRole("status").textContent).toContain("$60 short");
    expect(container.querySelector(".tl-invest b")?.textContent).toBe("$0");
  });
});

describe("Scheduled tasks", () => {
  const tasks = [
    { ...base.tasks[0], id: "past", title: "Earlier task", due: "2025-05-20" },
    { ...base.tasks[0], id: "current", title: "Current task", due: base.today },
    { ...base.tasks[0], id: "later", title: "Later task", due: "2035-02-20" },
    { ...base.tasks[0], id: "undated", title: "Undated task", due: null },
  ];
  it("lists every task once when the forecast is blocked", () => {
    render(<PlanAhead plan={{ ...plan, forecast: [], tasks }} />);
    for (const task of tasks) expect(screen.getByText(task.title)).toBeTruthy();
    expect(screen.getByText(/No forecast yet/)).toBeTruthy();
  });
  it("keeps unmatched dated tasks outside the timeline and preserves the original schedule", () => {
    render(<PlanAhead plan={{ ...plan, tasks }} />);
    fireEvent.change(screen.getByLabelText("one-off cost"), { target: { value: "150" } });
    expect(screen.getByText("Current task").closest(".timeline")).toBeTruthy();
    expect(screen.getByText("Earlier task").closest(".timeline")).toBeNull();
    expect(screen.getByText("Later task").closest(".timeline")).toBeNull();
    expect(screen.getByText("Undated task").closest(".timeline")).toBeNull();
  });
});

describe("Forecast decisions", () => {
  it("advertises only available chart series when the investment or range is missing", () => {
    const { container, rerender } = render(
      <Forecast plan={{ ...plan, headline: { ...plan.headline, investNote: "Missing input" } }} />,
    );
    const chart = () => container.querySelector("figure")?.getAttribute("aria-label");
    expect(chart()).toBe("Month-end cash forecast");
    expect(container.querySelector(".legend .swatch.invest")).toBeNull();
    expect(container.querySelector(".legend .swatch.range")).toBeNull();
    expect(container.querySelector(".networth figure")?.getAttribute("aria-label")).not.toContain("range");
    rerender(
      <Forecast
        plan={{ ...plan, forecast: forecast.map((row) => ({ ...row, toInvest: null, low: 400, high: 800 })) }}
      />,
    );
    expect(chart()).toMatch(/80 percent range/);
    expect(chart()).not.toContain("money to invest");
    rerender(<Forecast plan={plan} />);
    expect(chart()).toContain("money to invest");
    expect(chart()).not.toContain("80 percent range");
  });

  it("shows the cash gap, date and next steps before the net worth chart", () => {
    const { container } = render(
      <Forecast
        plan={{
          ...plan,
          headline: {
            ...plan.headline,
            lowestMonth: forecast[1].month,
            lowestMonthEnd: 480,
            cash: { total: 520, asOf: base.today },
          },
          forecast: [forecast[0], { ...forecast[1], end: 480 }],
        }}
      />,
    );
    const summary = container.querySelector(".page-head")?.textContent ?? "";
    expect(summary).toContain("$120 below");
    expect(summary).toContain("$80 below");
    expect(summary).toContain(monthLabel(forecast[1].month));
    expect(summary).toContain(money(plan.headline.forecastFloor));
    expect(container.querySelector('a[href="#/plan"]')).toBeTruthy();
    expect(container.querySelector("figure")?.getAttribute("aria-label")).toMatch(/cash forecast/);
    const jump = screen.getByRole("button", { name: /Net worth by month/ });
    const target = screen.getByRole("heading", { name: "Net worth by month" });
    expect(jump.getAttribute("aria-controls")).toBe(target.id);
    fireEvent.click(jump);
    expect(document.activeElement).toBe(target);
  });
  it("keeps warnings visible, opens every table for print and restores the reader's choices", () => {
    const { container } = render(<Forecast plan={base} />);
    for (const warning of base.netWorthForecast?.warnings ?? []) {
      expect(screen.getByText(warning).closest("details")).toBeNull();
    }
    const folds = [...container.querySelectorAll("details")];
    expect(folds.length).toBeGreaterThanOrEqual(4);
    for (const table of container.querySelectorAll("table")) expect(table.closest("details")?.open).toBe(false);
    folds[0].open = true;
    fireEvent(window, new Event("beforeprint"));
    expect(folds.every((d) => d.open)).toBe(true);
    fireEvent(window, new Event("afterprint"));
    expect(folds.filter((d) => d.open)).toEqual([folds[0]]);
  });
});

it("withholds investment suggestions when the current limit is absent without a note", () => {
  const { container } = render(
    <PlanAhead plan={{ ...plan, headline: { ...plan.headline, investToday: null, investNote: null } }} />,
  );
  expect(screen.getByRole("status").textContent).toContain("unknown");
  expect(container.querySelector(".tl-invest")?.textContent).toContain("unknown");
  expect(container.querySelector(".chart-box")).toBeNull();
});
