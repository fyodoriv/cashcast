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

it("runs the eight checks without acknowledgements and separates owner decisions from missing data", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 0, 4, 12));
  const report = weeklyData([
    check("category-decisions", "MoneyWiz", "open", { value: "2" }),
    check("data-check-items", "Data", "open", {
      items: ["A", "B"].map((id) => ({
        id,
        kind: "transfer-pair",
        title: id,
        name: id,
        count: 3,
        rows: 3,
        months: [],
        gap: null,
        reasons: [],
        ask: "",
        link: null,
        next: { text: "", who: "you" },
      })),
    }),
    check("card-sign", "Downloads", "open"),
  ]);
  vi.spyOn(api, "fetchWeekly").mockResolvedValue(report);
  show();
  await screen.findByText(/Payment checks are incomplete/);
  expect(screen.queryAllByRole("checkbox")).toHaveLength(0);
  expect(screen.getByRole("link", { name: "2 category decisions" }).getAttribute("href")).toBe("#/fixcategories");
  expect(screen.getByRole("link", { name: "2 account groups with transfers" }).getAttribute("href")).toBe(
    "#/fixcategories?group=transfers-to-check",
  );
  expect(document.body.textContent).not.toMatch(/transfer matches/);
  const evidence = screen.getByText("Automatic checks").closest("details");
  expect(evidence?.open).toBe(false);
  fireEvent.click(screen.getByText("Automatic checks"));
  expect(within(screen.getByRole("list", { name: "Monthly checks" })).getAllByRole("listitem")).toHaveLength(8);
  expect(document.body.textContent).not.toMatch(/CANARY|redeem balances|check that every card/i);
});

it("shows progress above the automatic checks and no signals or instructions during a read", () => {
  vi.spyOn(api, "fetchWeekly").mockReturnValue(new Promise(() => {}));
  show();
  fireEvent.click(screen.getByText("Automatic checks"));
  const list = screen.getByRole("list", { name: "Monthly checks" });
  expect(list.querySelectorAll('[aria-busy="true"]')).toHaveLength(8);
  expect(document.body.textContent).not.toMatch(/CANARY|redeem balances|check that every card/i);
  const timeline = screen.getByText("Monthly progress");
  expect(timeline.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(screen.queryByRole("checkbox")).toBeNull();
});

it("does not ask about a stale decision or claim a missing check passed", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 0, 4, 12));
  vi.spyOn(api, "fetchWeekly").mockResolvedValue(
    weeklyData([check("category-decisions", "MoneyWiz", "open", { measuredOn: "2026-01-03", value: "2" })]),
  );
  show();
  await screen.findByText(/Payment checks are incomplete/);
  expect(screen.queryByText("Decisions for you")).toBeNull();
  expect(screen.getByText("Monthly records").closest("li")?.dataset.state).toBe("blocked");
  expect(document.body.textContent).not.toMatch(/CANARY|redeem balances|considering a transfer/i);
});

it("keeps the last results through a new run and a failed read, marked as earlier", async () => {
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
  expect(screen.queryByText(/CANARY manual step/)).toBeNull();
  const run = { stage: "Forecast", done: ["Bank balances"], failed: [], running: true };
  vi.mocked(session.useSessionRun).mockReturnValue(run);
  view.rerender(page());
  expect(screen.getByText(/Checking Forecast/)).toBeTruthy();
  expect(screen.getByText(/Completed · Bank balances/)).toBeTruthy();
  const note = () => document.querySelector(".stale-note")?.textContent;
  expect(screen.getByText(/CANARY signal/)).toBeTruthy();
  expect(note()).toMatch(/Read at .*A check is running\. Do not pay, transfer or invest/);
  expect(screen.queryByText(/CANARY manual step/)).toBeNull();
  expect(fetch).toHaveBeenCalledTimes(1);
  vi.mocked(session.useSessionRun).mockReturnValue({ ...run, running: false, done: [...run.done, run.stage] });
  view.rerender(page());
  await screen.findByText("Records from an earlier read.");
  expect(fetch).toHaveBeenCalledTimes(2);
  expect(screen.getByText(/CANARY signal/)).toBeTruthy();
  expect(screen.getByText("Could not read the monthly review.", { exact: false })).toBeTruthy();
  expect(note()).toMatch(/Do not pay, transfer or invest/);
  expect(screen.queryByText(/CANARY manual step/)).toBeNull();
  fetch.mockResolvedValueOnce({ ...report, actions: { ...report.actions, stale: true } });
  fireEvent.click(screen.getByRole("button", { name: "Refresh checks" }));
  await screen.findByText(/Payment checks are incomplete/);
  expect(document.body.textContent).not.toMatch(/CANARY/);
});

it("loads the automatic checks when only the task sync needs review and keeps money steps hidden", async () => {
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
  expect(screen.getByText("Automatic checks")).toBeTruthy();
  expect(document.body.textContent).not.toMatch(/CANARY|redeem balances/i);
});

it("shows monthly progress and owner decisions before card details during a hold", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 0, 4, 12));
  const report = weeklyData([
    check("category-decisions", "MoneyWiz", "open", { value: "2" }),
    check("card-sign", "Downloads", "open"),
  ]);
  report.cardReviews = [
    {
      name: "CANARY card",
      targetCents: 1200,
      reviewOn: "2026-01-09",
      closesOn: "2026-01-11",
      statement: { remainingCents: 9204, due: "2026-01-07", autopay: "unknown", asOf: report.today },
      referenceCents: 17918,
      afterBillCents: 8714,
      referenceAsOf: report.today,
      scheduledCents: null,
      manualCents: null,
      extraCents: null,
      missing: ["No verified schedule."],
    },
  ];
  vi.spyOn(api, "fetchWeekly").mockResolvedValue(report);
  show();
  const box = await screen.findByRole("region", { name: "Card payments" });
  const timeline = screen.getByRole("region", { name: "Monthly progress" });
  const decisions = screen.getByRole("region", { name: "Owner decisions" });
  expect(within(decisions).getByRole("link", { name: "2 category decisions" }).getAttribute("href")).toBe(
    "#/fixcategories",
  );
  expect(timeline.compareDocumentPosition(decisions) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(decisions.compareDocumentPosition(box) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(box.textContent).toMatch(/CANARY card.*179.18.*unverified.*92.04.*Jan.? 7/i);
  expect(box.textContent).toMatch(/No verified schedule/);
  expect(box.textContent).toContain("If the bill clears · about $87.14 left");
  expect(box.textContent).not.toMatch(/Manual Unconfirmed|Extra after bill Unconfirmed/);
  expect(box.textContent).not.toMatch(/\$0|Pay now|Send now|Nothing due/i);
});
