import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import * as api from "../api";
import type { Plan } from "../types";
import * as session from "../useSessionRun";
import { MonthlyReview, MonthlySession } from "../views/MonthlyReview";
import fixture from "./fixture.json";
import { check, weeklyData } from "./weeklyTopFixture";

const plan = fixture.plan as unknown as Plan;
const example = {
  ...plan,
  today: "2026-01-04",
  sections: plan.sections.map((s) =>
    s.id === "review" ? { ...s, markdown: `${s.markdown}\n\n**Signals this month:**\n- CANARY signal.\n` } : s,
  ),
};

function page() {
  return (
    <MonthlySession plan={example}>
      <MonthlyReview plan={example} />
    </MonthlySession>
  );
}

function show() {
  vi.spyOn(session, "useSessionRun").mockReturnValue(undefined);
  vi.spyOn(api, "fetchPlan").mockResolvedValue(example);
  return render(page());
}

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

it("shows progress above the checklist and no signals or instructions during a read", () => {
  vi.spyOn(api, "fetchWeekly").mockReturnValue(new Promise(() => {}));
  show();
  const list = screen.getByRole("list", { name: "Monthly checks" });
  expect(list.querySelectorAll('[aria-busy="true"]')).toHaveLength(8);
  expect(document.body.textContent).not.toMatch(/CANARY|redeem balances|check that every card/i);
  const timeline = screen.getByText("Monthly progress");
  expect(timeline.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(screen.getByText("After the review")).toBeTruthy();
});

it("never treats manual marks as payment checks when evidence is missing", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 0, 4, 12));
  vi.spyOn(api, "fetchWeekly").mockResolvedValue(weeklyData([check("card-sign", "Downloads", "open")]));
  show();
  await screen.findByText(/Payment checks are incomplete/);
  const list = screen.getByRole("list", { name: "Monthly checks" });
  for (const mark of within(list).getAllByRole("checkbox")) fireEvent.click(mark);
  expect(screen.getByText("All 8 steps reviewed")).toBeTruthy();
  expect(document.body.textContent).not.toMatch(/CANARY|redeem balances|considering a transfer/i);
  expect(screen.getByText(/Payment checks are incomplete/)).toBeTruthy();
});

it("retires completed results when a new run begins and reloads them after it ends", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 0, 4, 12));
  const report = weeklyData([check("card-sign", "Downloads", "pass")]);
  report.status?.checks.push(
    check("moneywiz-coverage", "MoneyWiz", "pass", {
      value: "100 of 100 MoneyWiz rows (100.0 %), 0 bank rows not in MoneyWiz",
    }),
  );
  report.actions.payments = [
    { status: "Pay", subject: "Test", asOf: report.today, next: "CANARY manual step", evidence: "Test bill" },
  ];
  const fetch = vi.spyOn(api, "fetchWeekly").mockResolvedValueOnce(report).mockRejectedValueOnce(new Error("CANARY"));
  const view = show();
  await screen.findByText(/CANARY signal/);
  expect(screen.getByText(/CANARY manual step/)).toBeTruthy();
  const run = { stage: "Forecast", done: ["Bank balances"], failed: [], running: true };
  vi.mocked(session.useSessionRun).mockReturnValue(run);
  view.rerender(page());
  expect(screen.getByText(/Checking Forecast/)).toBeTruthy();
  expect(screen.getByText(/Completed · Bank balances/)).toBeTruthy();
  expect(document.body.textContent).not.toMatch(/CANARY/);
  expect(fetch).toHaveBeenCalledTimes(1);
  vi.mocked(session.useSessionRun).mockReturnValue({ ...run, running: false, done: [...run.done, run.stage] });
  view.rerender(page());
  await screen.findByText("Current records unavailable.");
  expect(fetch).toHaveBeenCalledTimes(2);
  expect(document.body.textContent).not.toMatch(/CANARY/);
  fetch.mockResolvedValueOnce({ ...report, actions: { ...report.actions, stale: true } });
  fireEvent.click(screen.getByRole("button", { name: "Refresh checks" }));
  await screen.findByText(/Payment checks are incomplete/);
  expect(document.body.textContent).not.toMatch(/CANARY/);
});

it("loads the checklist when only the task sync needs review and keeps money steps hidden", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 0, 4, 12));
  const report = weeklyData([check("card-sign", "Downloads", "open")]);
  const load = vi.spyOn(api, "fetchWeekly").mockResolvedValue(report);
  vi.spyOn(api, "fetchPlan").mockResolvedValue(example);
  vi.spyOn(session, "useSessionRun").mockReturnValue({
    stage: "",
    done: ["Forecast"],
    failed: ["Reminders and calendar"],
    running: false,
  });
  render(page());
  await screen.findByText(/Payment checks are incomplete/);
  expect(load).toHaveBeenCalledTimes(1);
  expect(screen.getByRole("list", { name: "Monthly checks" })).toBeTruthy();
  expect(document.body.textContent).not.toMatch(/CANARY|redeem balances/i);
});
