import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import App, { Shell } from "../App";
import * as api from "../api";
import type { Plan, Weekly as Report, UserSummary } from "../types";
import * as session from "../useSessionRun";
import { MonthlyReview, MonthlySession } from "../views/MonthlyReview";
import { SectionView } from "../views/SectionView";
import { StaleNote } from "../views/StaleNote";
import { Weekly } from "../views/Weekly";
import fixture from "./fixture.json";
import { monthlyFacts } from "./monthlyFixture";
import { check, readyReport } from "./weeklyTopFixture";

// What was read stays on screen: during a run, on a new revision, after a failure and across
// views. Only a newer read replaces it, and only the owner's Refresh clears the engine cache.

// jsdom has no ResizeObserver; the charts need one.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;

const plan = { ...fixture.plan, today: "2026-01-04" } as unknown as Plan;
const run = { stage: "", done: [], failed: [], running: false, generation: "one", revision: "first" };
const shown = () => screen.queryByText(/^Weekly sync:/);
const note = () => document.querySelector(".stale-note");
const never = () => new Promise<never>(() => {});

function setup() {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 0, 4, 12));
  const status = vi.spyOn(session, "useSessionRun").mockReturnValue(run);
  const report = readyReport();
  const load = vi.fn<typeof api.fetchWeekly>().mockResolvedValue(report);
  const view = () => <Weekly user={report.user.name} api={{ load }} />;
  return { status, report, load, view };
}
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

const refreshFlags = (load: ReturnType<typeof setup>["load"]) => load.mock.calls.map((c) => c[2]);

it("keeps the report on screen while a check runs, without asking the engine to clear anything", async () => {
  const { status, load, view } = setup();
  const { rerender } = render(view());
  await screen.findByText(/^Weekly sync:/);

  status.mockReturnValue({ ...run, running: true, stage: "Checking the banks", generation: "two" });
  rerender(view());
  expect(shown()).toBeTruthy();
  expect(note()?.textContent).toContain("A check is running");
  expect(load).toHaveBeenCalledTimes(1);

  load.mockReturnValue(never());
  status.mockReturnValue({ ...run, generation: "two", revision: "second" });
  rerender(view());
  expect(shown()).toBeTruthy();
  expect(note()?.textContent).toContain("refreshing");
  expect(refreshFlags(load)).toEqual([undefined, undefined]);
});

it("replaces the report in place when a newer read arrives", async () => {
  const { status, load, report, view } = setup();
  const { rerender } = render(view());
  await screen.findByText(/^Weekly sync:/);
  load.mockResolvedValue({ ...report, notes: { ...report.notes, today: ["CANARY newer note"] } } as Report);
  status.mockReturnValue({ ...run, revision: "second" });
  rerender(view());
  expect(shown()).toBeTruthy();
  await screen.findByText("CANARY newer note");
  expect(note()).toBeNull();
});

it("keeps the report beside the error when a newer read fails", async () => {
  const { status, load, view } = setup();
  const { rerender } = render(view());
  await screen.findByText(/^Weekly sync:/);
  load.mockRejectedValue(new Error("CANARY broken"));
  status.mockReturnValue({ ...run, revision: "second" });
  rerender(view());
  await screen.findByRole("button", { name: "Try again" });
  expect(shown()).toBeTruthy();
  expect(note()?.textContent).toContain("The latest check failed");
});

it("does not read again across views until an input changes", async () => {
  const { status, report } = setup();
  const read = vi.spyOn(api, "fetchWeekly").mockResolvedValue(report);
  const monthly = vi.spyOn(api, "fetchPlan").mockResolvedValue(plan);
  const page = (route: string) => (
    <MonthlySession plan={plan}>
      {route === "weekly" ? <Weekly user={plan.user.name} api={{ load: api.fetchWeekly }} /> : null}
      {route === "monthly" ? <MonthlyReview plan={plan} /> : null}
    </MonthlySession>
  );
  const { rerender } = render(page("monthly"));
  await screen.findByText("Current records loaded.");
  rerender(page("elsewhere"));
  rerender(page("weekly"));
  expect(shown()).toBeTruthy();
  expect(read).toHaveBeenCalledTimes(1);

  read.mockReturnValue(never());
  monthly.mockReturnValue(never());
  status.mockReturnValue({ ...run, revision: "second" });
  rerender(page("monthly"));
  expect(note()?.textContent).toContain("refreshing");
  expect(screen.getByRole("list", { name: "Monthly checks" }).textContent).not.toMatch(/Checking…|Unavailable/);
  expect(read).toHaveBeenCalledTimes(2);
});

it("shows the kept report at once on a new page, marked as an earlier read", async () => {
  const { report } = setup();
  const kept = vi.fn(async () => ({
    kept: { readAt: "2026-01-04T09:05:00", older: false },
    report: { ...report, monthly: undefined, automatic: undefined },
  }));
  render(<Weekly user={report.user.name} api={{ load: never, kept }} />);
  await screen.findByText(/^Weekly sync:/);
  expect(note()?.textContent).toContain("Do not pay, transfer or invest");
});

it("shows the time the engine read a reused report, not the time the page asked", async () => {
  const { report, load } = setup();
  load.mockResolvedValue({ ...report, readAt: "2026-01-04T09:05:00" });
  render(<Weekly user={report.user.name} api={{ load }} />);
  await screen.findByText(/Read at 0?9:05/);
});

it("drops the report when the person changes", async () => {
  const { report, load } = setup();
  const { rerender } = render(<Weekly user={report.user.name} api={{ load }} />);
  await screen.findByText(/^Weekly sync:/);
  load.mockReturnValue(never());
  rerender(<Weekly user="sam" api={{ load }} />);
  expect(shown()).toBeNull();
  // A late or wrong answer for the other person is never shown either.
  load.mockResolvedValue(report);
  cleanup();
  render(<Weekly user="sam" api={{ load }} />);
  await screen.findByRole("button", { name: "Try again" });
  expect(shown()).toBeNull();
});

it("asks the engine to read again only when the owner presses Refresh", async () => {
  const { load, view } = setup();
  render(view());
  await screen.findByText(/^Weekly sync:/);
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await waitFor(() => expect(load).toHaveBeenCalledTimes(2));
  expect(refreshFlags(load)).toEqual([undefined, true]);
  expect(shown()).toBeTruthy();
});

it("does not mark checks as done on an earlier read", async () => {
  const { status, load, view } = setup();
  const { rerender } = render(view());
  await screen.findByText(/^Weekly sync:/);
  const steps = () => screen.getByRole("region", { name: "Weekly progress" });
  const before = steps().querySelectorAll('[data-state="done"]').length;
  expect(before).toBeGreaterThan(0);
  load.mockReturnValue(never());
  status.mockReturnValue({ ...run, revision: "second" });
  rerender(view());
  expect(steps().querySelectorAll('[data-state="done"]').length).toBe(0);
});

it("does not count a monthly step as done on an earlier read", async () => {
  const { status, report } = setup();
  monthlyFacts(report);
  report.status?.checks.push(
    check("moneywiz-coverage", "MoneyWiz", "pass", {
      measuredOn: report.today,
      value: "100 of 100 MoneyWiz rows (100.0 %), 0 bank rows not in MoneyWiz",
    }),
  );
  report.fiveDay.rows[0].orders = "not applicable";
  const read = vi.spyOn(api, "fetchWeekly").mockResolvedValue(report);
  vi.spyOn(api, "fetchPlan").mockResolvedValue(plan);
  const page = () => <MonthlyReview plan={plan} />;
  const { rerender } = render(page());
  await screen.findByText("No decisions needed.");
  const steps = () => screen.getByRole("region", { name: "Monthly progress" });
  expect(steps().querySelectorAll('[data-state="done"]').length).toBeGreaterThan(1);

  read.mockReturnValue(never());
  status.mockReturnValue({ ...run, revision: "second" });
  rerender(page());
  expect(steps().querySelectorAll('[data-state="done"]').length).toBe(0);
  expect(screen.queryByText("No decisions needed.")).toBeNull();
  expect(screen.getByRole("list", { name: "Monthly checks" }).textContent).not.toContain("Verified");

  cleanup();
  read.mockRejectedValue(new Error("CANARY broken"));
  status.mockReturnValue({ ...run, revision: "first" });
  vi.spyOn(api, "fetchWeeklyKept").mockResolvedValue({ kept: { readAt: "2026-01-04T09:05:00", older: true }, report });
  vi.spyOn(api, "fetchPlanKept").mockResolvedValue({
    kept: { readAt: "2026-01-04T09:05:00", older: true },
    report: plan,
  });
  render(page());
  await screen.findByRole("list", { name: "Monthly checks" });
  expect(steps().querySelectorAll('[data-state="done"]').length).toBe(0);
  expect(screen.queryByText("No decisions needed.")).toBeNull();
});

it("does not promise a running check when none runs", () => {
  const readAt = new Date(2026, 0, 4, 9, 5);
  for (const state of ["failed", "earlier"] as const) {
    const { container } = render(<StaleNote readAt={readAt} state={state} />);
    expect(container.textContent).not.toContain("until the check finishes");
    expect(container.textContent).toContain("until a new check passes");
    cleanup();
  }
  const { container } = render(<StaleNote readAt={readAt} state="running" />);
  expect(container.textContent).toContain("until the check finishes");
});

it("asks for a new plan too when the owner presses Refresh", async () => {
  const { report } = setup();
  vi.spyOn(api, "fetchWeekly").mockResolvedValue(report);
  const read = vi.spyOn(api, "fetchPlan").mockResolvedValue(plan);
  render(<MonthlyReview plan={plan} />);
  await screen.findByText("Current records loaded.");
  fireEvent.click(screen.getByRole("button", { name: /Refresh/ }));
  await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
  expect(read.mock.calls[1][2]).toBe(true);
});

it("shows kept records when the kept plan and report are from different days", async () => {
  const { report } = setup();
  vi.spyOn(api, "fetchWeekly").mockReturnValue(never());
  vi.spyOn(api, "fetchPlan").mockReturnValue(never());
  const kept = { readAt: "2026-01-03T09:05:00", older: true };
  vi.spyOn(api, "fetchWeeklyKept").mockResolvedValue({ kept, report });
  vi.spyOn(api, "fetchPlanKept").mockResolvedValue({ kept, report: { ...plan, today: "2026-01-03" } });
  render(<MonthlyReview plan={plan} />);
  await screen.findByRole("list", { name: "Monthly checks" });
  await waitFor(() => expect(note()?.textContent).toContain("Do not pay, transfer or invest"));
  expect(screen.queryByText("Current records unavailable.")).toBeNull();
});

it("shows the last forecast from kept files of different days", async () => {
  const { report } = setup();
  report.status?.checks.push(check("forecast-run", "Forecast", "pass"));
  vi.spyOn(api, "fetchWeekly").mockReturnValue(never());
  vi.spyOn(api, "fetchPlan").mockReturnValue(never());
  const kept = { readAt: "2026-01-03T09:05:00", older: true };
  vi.spyOn(api, "fetchWeeklyKept").mockResolvedValue({ kept, report });
  vi.spyOn(api, "fetchPlanKept").mockResolvedValue({ kept, report: { ...plan, today: "2026-01-03" } });
  render(
    <Shell
      plan={plan}
      users={fixture.users as UserSummary[]}
      user={plan.user.name}
      setUser={() => {}}
      initialView="forecast"
      onChanged={() => {}}
    />,
  );
  await waitFor(() => expect(note()?.textContent).toContain("Do not pay, transfer or invest"));
  expect(screen.queryByText("Reading the latest forecast")).toBeNull();
});

it("marks a kept plan as an earlier read on a plan page", async () => {
  setup();
  sessionStorage.removeItem("cashcast-person");
  location.hash = "#/payments";
  vi.spyOn(api, "fetchUsers").mockResolvedValue(fixture.users as UserSummary[]);
  vi.spyOn(api, "fetchPlan").mockReturnValue(never());
  const kept = { readAt: "2026-01-04T09:05:00", older: false };
  vi.spyOn(api, "fetchPlanKept").mockResolvedValue({ kept, report: plan });
  render(<App />);
  await waitFor(() => expect(note()?.textContent).toMatch(/Read at 0?9:05/));
  location.hash = "";
});

it("labels a plan section with the time it was read", () => {
  setup();
  render(<SectionView plan={{ ...plan, readAt: "2026-01-04T09:05:00" }} title="Payments" ids={["payments"]} />);
  expect(screen.getByText(/^Read at 0?9:05/)).toBeTruthy();
});

/** A report with one verified account and one action for today. */
function investing(report: Report): Report {
  report.fiveDay = {
    allVerified: true,
    rows: [
      {
        account: "CANARY account",
        holdings: report.today,
        balance: report.today,
        orders: report.today,
        status: "Verified",
        cause: "",
      },
    ],
  };
  report.actions.rows = [{ when: "Today", action: "CANARY move", why: "", planB: "" }];
  return report;
}

/** The actions and the accounts stay on screen, and neither reads as checked now. */
function expectInvestmentsDated() {
  expect(screen.getByText("CANARY move")).toBeTruthy();
  expect(screen.queryByRole("list", { name: "Proposed actions" })).toBeNull();
  expect(screen.getByRole("list", { name: /^Actions listed at / })).toBeTruthy();
  expect(screen.getByText(/^Listed at .+\. Check again first\.$/)).toBeTruthy();
  const invest = document.querySelector("#report-invest") as HTMLElement;
  expect(invest.textContent).toContain("1 of 1 accounts verified at that read");
  expect(invest.textContent).not.toContain("Verified accounts");
  expect(invest.textContent).not.toMatch(/accounts verified\./);
}

it("shows investments as of their read while a check runs", async () => {
  const { status, report, view } = setup();
  investing(report);
  const { rerender } = render(view());
  await screen.findByRole("list", { name: "Proposed actions" });
  expect(screen.queryByText(/Check again first/)).toBeNull();

  status.mockReturnValue({ ...run, running: true, stage: "Checking the banks", generation: "two" });
  rerender(view());
  expectInvestmentsDated();
});

it("shows investments as of their read after a failed read", async () => {
  const { status, report, load, view } = setup();
  investing(report);
  const { rerender } = render(view());
  await screen.findByRole("list", { name: "Proposed actions" });
  load.mockRejectedValue(new Error("CANARY broken"));
  status.mockReturnValue({ ...run, revision: "second" });
  rerender(view());
  await screen.findByRole("button", { name: "Try again" });
  expectInvestmentsDated();
});

it("shows investments of an older kept copy as of its read", async () => {
  const { report } = setup();
  investing(report);
  const old = { ...report, today: "2026-01-03", numbersAsOf: "2026-01-03" } as Report;
  old.actions = { ...old.actions, asOf: "2026-01-03" };
  old.actions.payments = old.actions.payments?.map((p) => ({ ...p, asOf: "2026-01-03" }));
  for (const c of old.status?.checks ?? []) c.measuredOn = "2026-01-03";
  const kept = vi.fn(async () => ({ kept: { readAt: "2026-01-03T09:05:00", older: true }, report: old }));
  render(<Weekly user={report.user.name} api={{ load: never, kept }} />);
  await screen.findByText("CANARY move");
  expectInvestmentsDated();
});

const partly: [string, string[]][] = [
  ["a transfers error", ["Transfers"]],
  ["a failed category check", ["MoneyWiz checks"]],
];

it.each(partly)("never replaces a complete report after %s", async (_, incomplete) => {
  const { status, report, load, view } = setup();
  report.notes.today = ["CANARY complete note"];
  const { rerender } = render(view());
  await screen.findByText("CANARY complete note");
  load.mockResolvedValue({ ...report, incomplete, notes: { ...report.notes, today: ["CANARY partial note"] } });
  status.mockReturnValue({ ...run, revision: "second" });
  rerender(view());
  await screen.findByRole("button", { name: "Try again" });
  expect(screen.getByText("CANARY complete note")).toBeTruthy();
  expect(screen.queryByText("CANARY partial note")).toBeNull();
  expect(document.body.textContent).toContain(`Could not read: ${incomplete[0]}.`);
  expect(note()?.textContent).toContain("The latest check failed");
});

it.each(partly)("shows the complete kept copy on a new page after %s", async (_, incomplete) => {
  const { report, load } = setup();
  load.mockResolvedValue({ ...report, incomplete, notes: { ...report.notes, today: ["CANARY partial note"] } });
  const copy = { ...report, notes: { ...report.notes, today: ["CANARY complete note"] } };
  const kept = vi.fn(async () => ({
    kept: { readAt: "2026-01-04T09:05:00", older: false, complete: true },
    report: copy,
  }));
  render(<Weekly user={report.user.name} api={{ load, kept }} />);
  await screen.findByRole("button", { name: "Try again" });
  expect(screen.getByText("CANARY complete note")).toBeTruthy();
  expect(screen.queryByText("CANARY partial note")).toBeNull();
  expect(note()?.textContent).toMatch(/Read at 0?9:05/);
});

it("shows an incomplete report when no complete copy exists", async () => {
  const { report, load } = setup();
  load.mockResolvedValue({
    ...report,
    incomplete: ["Transfers"],
    notes: { ...report.notes, today: ["CANARY partial note"] },
  });
  const kept = vi.fn(async () => ({
    kept: { readAt: "2026-01-04T09:05:00", older: false, complete: false },
    report,
  }));
  render(<Weekly user={report.user.name} api={{ load, kept }} />);
  await screen.findByText("CANARY partial note");
  expect(screen.getByText("Could not read: Transfers.")).toBeTruthy();
  const step = screen.getByRole("region", { name: "Weekly progress" }).querySelector("li");
  expect(step?.textContent).toContain("Report data");
  expect(step?.getAttribute("data-state") ?? step?.querySelector("[data-state]")?.getAttribute("data-state")).toBe(
    "blocked",
  );
});

it("names the failed part on the monthly view and does not call its records current", async () => {
  const { report } = setup();
  monthlyFacts(report);
  vi.spyOn(api, "fetchWeekly").mockResolvedValue({ ...report, incomplete: ["Budgets"] });
  vi.spyOn(api, "fetchPlan").mockResolvedValue(plan);
  vi.spyOn(api, "fetchWeeklyKept").mockResolvedValue(null);
  render(<MonthlyReview plan={plan} />);
  await screen.findByText("Could not read: Budgets.");
  expect(screen.queryByText("Current records loaded.")).toBeNull();
});

it("does not call a person without MoneyWiz a failed read", async () => {
  const { report, load } = setup();
  const none = { ...report, moneywiz: { error: "CANARY no database" } } as Report;
  load.mockResolvedValue(none);
  const kept = vi.fn(async () => ({
    kept: { readAt: "2026-01-04T09:05:00", older: false, complete: true },
    report: none,
  }));
  render(<Weekly user={report.user.name} api={{ load, kept }} />);
  await screen.findByText(/^Weekly sync:/);
  await waitFor(() => expect(load).toHaveBeenCalled());
  await new Promise((done) => setTimeout(done, 20));
  expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  expect(screen.queryByText(/^Could not read/)).toBeNull();
});
