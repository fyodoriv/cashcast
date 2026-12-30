import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import * as api from "../api";
import type { Plan } from "../types";
import * as session from "../useSessionRun";
import { MonthlyReview, MonthlySession } from "../views/MonthlyReview";
import { Weekly } from "../views/Weekly";
import fixture from "./fixture.json";
import { monthlyFacts } from "./monthlyFixture";
import { check, readyReport } from "./weeklyTopFixture";

const plan = { ...fixture.plan, today: "2026-01-04" } as unknown as Plan;
function page(route: string, owner = plan) {
  return (
    <MonthlySession plan={owner}>
      {route === "weekly" ? (
        <Weekly user={owner.user.name} api={{ load: api.fetchWeekly }} />
      ) : route === "monthly" ? (
        <MonthlyReview plan={owner} />
      ) : null}
    </MonthlySession>
  );
}

function setup() {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 0, 4, 12));
  const run = { stage: "", done: [], failed: [], running: false, generation: "one", revision: "first" };
  const status = vi.spyOn(session, "useSessionRun").mockReturnValue(run);
  const report = readyReport();
  const read = vi.spyOn(api, "fetchWeekly").mockResolvedValue(report);
  const monthly = vi.spyOn(api, "fetchPlan").mockResolvedValue(plan);
  return { run, status, read, monthly, report };
}
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.useRealTimers();
  history.replaceState(null, "", "/");
});

const step = (name: string) => screen.getByText(name).closest("li")?.dataset.state;

function withHistory(report: ReturnType<typeof readyReport>, value: string) {
  report.status?.checks.push(check("moneywiz-coverage", "MoneyWiz", "pass", { measuredOn: report.today, value }));
  return report;
}

const reconciled = "100 of 100 MoneyWiz rows (100.0 %), 0 bank rows not in MoneyWiz";

it("shows neither yesterday’s counts nor a rounded percentage as a completed history check", async () => {
  const { report } = setup();
  report.moneywiz.coverage = { percent: 100, since: "2025-01-01" };
  report.status?.checks.push(
    check("moneywiz-coverage", "MoneyWiz", "pass", {
      measuredOn: "2026-01-03",
      value: "9998 of 10000 MoneyWiz rows (100.0 %), 0 bank rows not in MoneyWiz",
    }),
  );
  render(page("monthly"));
  await screen.findByText("Current records loaded.");
  expect(step("Bank history")).toBe("blocked");
  expect(screen.queryByText(/unmatched MoneyWiz records/)).toBeNull();
});

it("resolves the same core checks automatically on both routes and drops them on a new revision", async () => {
  const { run, status, report, read } = setup();
  monthlyFacts(withHistory(report, reconciled));
  const { rerender } = render(page("weekly"));
  await screen.findByText(/^Weekly sync:/);
  expect(step("Questions")).toBe("done");
  expect(step("Monthly review")).toBe("done");
  rerender(page("monthly"));
  await screen.findByText("Current records loaded.");
  expect(step("Bank history")).toBe("done");
  expect(step("Monthly records")).toBe("done");
  expect(screen.queryByRole("checkbox")).toBeNull();
  expect(screen.getByText(/2 unverified/)).toBeTruthy();
  rerender(page("weekly"));
  await screen.findByText(/^Weekly sync:/);
  expect(step("Monthly review")).toBe("done");
  read.mockResolvedValueOnce({ ...report, monthly: undefined });
  status.mockReturnValue({ ...run, revision: "next" });
  rerender(page("weekly"));
  await screen.findByText(/^Weekly sync:/);
  expect(step("Monthly review")).toBe("blocked");
});

it("counts last month's overage as information and releases only current next steps", async () => {
  const { report } = setup();
  monthlyFacts(withHistory(report, reconciled));
  if (report.monthly?.budget) report.monthly.budget.over = 1;
  report.fiveDay.rows[0].orders = "not applicable";
  report.actions.payments = [
    {
      status: "Transfer",
      subject: "Test",
      asOf: report.today,
      next: "CANARY verified next step",
      evidence: "Synthetic",
    },
  ];
  render(page("monthly"));
  await screen.findByText("No decisions needed.");
  expect(step("Monthly records")).toBe("done");
  expect(step("After the review")).toBe("input");
  expect(screen.getByText(/1 over budget/)).toBeTruthy();
  expect(screen.getByText(/CANARY verified next step/)).toBeTruthy();
});

it("holds future evidence and a shortfall without asking for an acknowledgement", async () => {
  const { report } = setup();
  monthlyFacts(withHistory(report, reconciled));
  if (report.monthly?.minimums) report.monthly.minimums.below = 1;
  report.fiveDay.rows[0].orders = "2030-01-01";
  render(page("monthly"));
  await screen.findByText("Current records loaded.");
  expect(step("After the review")).toBe("blocked");
  expect(screen.getByText(/2 on hold/)).toBeTruthy();
  expect(screen.queryByText("Decisions for you")).toBeNull();
});

it("keeps both views on hold when the payment review is stale", async () => {
  const { report } = setup();
  report.actions.stale = true;
  const { rerender } = render(page("monthly"));
  await screen.findByText(/Payment checks are incomplete/);
  expect(screen.queryByRole("checkbox")).toBeNull();
  expect(step("Monthly records")).toBe("blocked");
  rerender(page("weekly"));
  await screen.findByText("1 of 1 checks passed · 0 open");
  expect(step("Questions")).toBe("done");
  expect(step("Monthly review")).toBe("blocked");
  expect(step("Payment checks")).toBe("blocked");
});

it("requires fresh monthly facts on a new day even when the report revision did not change", async () => {
  const { read, report } = setup();
  monthlyFacts(withHistory(report, reconciled));
  const { rerender } = render(page("monthly"));
  await screen.findByText("Current records loaded.");
  expect(step("Monthly records")).toBe("done");
  rerender(page("elsewhere"));
  const today = "2026-01-05";
  vi.setSystemTime(new Date(2026, 0, 5, 12));
  read.mockResolvedValue(withHistory(readyReport({ ...report, today, numbersAsOf: today }), reconciled));
  rerender(page("weekly"));
  await screen.findByText(/^Weekly sync:/);
  expect(step("Questions")).toBe("done");
  expect(step("Monthly review")).toBe("blocked");
});

it.each([
  ["99 of 100 MoneyWiz rows (99.0 %), 0 bank rows not in MoneyWiz", "1 unmatched MoneyWiz record"],
  ["9998 of 10000 MoneyWiz rows (100.0 %), 0 bank rows not in MoneyWiz", "2 unmatched MoneyWiz records"],
  ["100 of 100 MoneyWiz rows (100.0 %), 1 bank rows not in MoneyWiz", "1 missing bank record"],
  ["CANARY malformed", "Exact history counts unavailable"],
])("keeps monthly reconciliation open despite a weekly pass for %s", async (value, hint) => {
  const { report } = setup();
  withHistory(report, value);
  report.actions.payments = [
    { status: "Pay", subject: "Test", asOf: report.today, next: "CANARY manual step", evidence: "Test bill" },
  ];
  const { rerender } = render(page("monthly"));
  await screen.findByText("Current records loaded.");
  expect(screen.queryByRole("checkbox")).toBeNull();
  expect(step("Monthly records")).toBe("blocked");
  const history = screen.getByRole("link", { name: "Bank history" });
  expect(history.getAttribute("href")).toBe("#/banksync");
  expect(history.closest("li")?.textContent).toContain(hint);
  expect(step("Bank history")).toBe("blocked");
  expect(screen.queryByText(/CANARY manual step/)).toBeNull();
  expect(document.body.textContent).not.toContain("100%");
  rerender(page("weekly"));
  await screen.findByText(/^Weekly sync:/);
  expect(step("Monthly review")).toBe("blocked");
});

it("reuses validated results across reviews and keeps them until a newer read replaces them", async () => {
  const { status, run, read, monthly } = setup();
  const { rerender } = render(page("weekly"));
  await screen.findByText(/^Weekly sync:/);
  rerender(page("monthly"));
  await screen.findByText("Current records loaded.");
  expect(read).toHaveBeenCalledTimes(1);
  rerender(page("elsewhere"));
  status.mockReturnValue(null);
  rerender(page("monthly"));
  expect(screen.queryByText("Current records loaded.")).toBeNull();
  expect(screen.getByRole("list", { name: "Monthly checks" }).textContent).not.toMatch(/Checking…|Unavailable/);
  expect(document.querySelector(".stale-note")).toBeTruthy();
  status.mockReturnValue(run);
  rerender(page("monthly"));
  await screen.findByText("Current records loaded.");
  expect(monthly).toHaveBeenCalledTimes(1);
  status.mockReturnValue({ ...run, revision: "next" });
  rerender(page("monthly"));
  expect(screen.queryByText("Current records loaded.")).toBeNull();
  await screen.findByText("Current records loaded.");
  expect(monthly).toHaveBeenCalledTimes(2);
  expect(read).toHaveBeenCalledTimes(2);
  rerender(page("weekly"));
  await screen.findByText(/^Weekly sync:/);
  expect(read).toHaveBeenCalledTimes(2);
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await screen.findByText(/^Weekly sync:/);
  expect(read).toHaveBeenCalledTimes(3);
  rerender(page("monthly"));
  await screen.findByText("Current records loaded.");
  expect(monthly).toHaveBeenCalledTimes(3);
  expect(read).toHaveBeenCalledTimes(3);
});

it("reads again after a run, shell plan change, archive, day change or failed refresh", async () => {
  const { run, status, read, report } = setup();
  const { rerender } = render(page("weekly"));
  await screen.findByText(/^Weekly sync:/);
  status.mockReturnValue({ ...run, generation: "second" });
  rerender(page("weekly"));
  expect(screen.getByText(/^Weekly sync:/)).toBeTruthy();
  expect(document.querySelector(".stale-note")).toBeTruthy();
  await screen.findByText(/^Weekly sync:/);
  expect(read).toHaveBeenCalledTimes(2);
  read.mockRejectedValueOnce(new Error("CANARY"));
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await screen.findByRole("button", { name: "Try again" });
  rerender(page("monthly"));
  await screen.findByText("Current records loaded.");
  expect(read).toHaveBeenCalledTimes(4);
  const next = { ...plan };
  rerender(page("weekly", next));
  await screen.findByText(/^Weekly sync:/);
  expect(read).toHaveBeenCalledTimes(5);
  rerender(page("elsewhere", next));
  history.replaceState(null, "", "#/weekly?week=2025-12-28");
  read.mockResolvedValueOnce({ ...report, live: false, week: "2025-12-28" });
  rerender(page("weekly", next));
  await screen.findByText(/Saved week of/);
  rerender(page("monthly", next));
  await screen.findByText("Current records loaded.");
  // The archive read did not change the inputs, so the live read is reused.
  expect(read).toHaveBeenCalledTimes(6);
  vi.setSystemTime(new Date(2026, 0, 5, 12));
  rerender(page("elsewhere", next));
  rerender(page("monthly", next));
  await screen.findByText("Records from an earlier read.");
  expect(document.querySelector(".stale-note")?.textContent).toMatch(/Do not pay, transfer or invest/);
  expect(read).toHaveBeenCalledTimes(7);
});

it("does not keep a report without a revision or for a mismatched person", async () => {
  const { read, status, run, report } = setup();
  status.mockReturnValue(undefined);
  const { rerender } = render(page("weekly"));
  await screen.findByText(/^Weekly sync:/);
  rerender(page("monthly"));
  await screen.findByText("Current records loaded.");
  expect(read).toHaveBeenCalledTimes(2);
  status.mockReturnValue(run);
  read.mockResolvedValueOnce({ ...report, user: { ...report.user, name: "sam" } });
  rerender(page("weekly"));
  await screen.findByText("The report does not match the selected person.", { exact: false });
  // The person's own earlier report stays; the other person's is never drawn or stored.
  expect(screen.getByText(/^Weekly sync:/)).toBeTruthy();
  expect(document.body.textContent).not.toMatch(/\bsam\b/i);
  rerender(page("monthly"));
  await screen.findByText("Current records loaded.");
  expect(read).toHaveBeenCalledTimes(4);
});

it("drops aborted reads after a newer revision wins the race", async () => {
  const { read, status, run, report } = setup();
  let finish = (_value: typeof report) => {};
  read.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  const { rerender } = render(page("weekly"));
  status.mockReturnValue({ ...run, revision: "next" });
  rerender(page("weekly"));
  await screen.findByText(/^Weekly sync:/);
  expect(read.mock.calls[0][3]?.aborted).toBe(true);
  finish({ ...report, actions: { ...report.actions, stale: true } });
  await Promise.resolve();
  rerender(page("monthly"));
  await screen.findByText("Current records loaded.");
  expect(read).toHaveBeenCalledTimes(2);
});
