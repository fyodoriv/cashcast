import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { Shell } from "../App";
import * as api from "../api";
import type { Plan, UserSummary } from "../types";
import * as session from "../useSessionRun";
import fixture from "./fixture.json";
import { check, readyReport } from "./weeklyTopFixture";

globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;
const plan = { ...fixture.plan, today: "2026-01-04" } as unknown as Plan;
const page = (live = false) => (
  <Shell
    plan={plan}
    users={fixture.users as UserSummary[]}
    user={plan.user.name}
    setUser={() => {}}
    onChanged={live ? () => {} : undefined}
  />
);
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.useRealTimers();
  history.replaceState(null, "", "/");
});

function currentReport() {
  const report = readyReport();
  report.status?.checks.push(check("forecast-run", "Forecast", "pass"), check("strategy-run", "Investments", "pass"));
  return report;
}

function strategyReads() {
  // Strategy keeps its API object at module scope, so observe the actual request.
  const request = vi.fn((_path: string) => new Promise<Response>(() => {}));
  vi.stubGlobal("fetch", request);
  return () => request.mock.calls.filter(([path]) => path.startsWith("/api/strategy?")).length;
}

it.each([
  "forecast-run",
  "strategy-run",
  "missing status",
  "missing checks",
  "stale report",
  "wrong person",
  "saved week",
])("keeps %s on hold on a direct Forecast visit and reload", async (reason) => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 0, 4, 12));
  history.replaceState(null, "", "#/forecast?section=strategy");
  vi.spyOn(session, "useSessionRun").mockReturnValue({
    running: false,
    stage: "",
    done: [],
    failed: [],
    revision: "one",
  });
  vi.spyOn(api, "fetchPlan").mockResolvedValue(plan);
  const report = currentReport();
  if (reason === "missing status") report.status = null;
  else if (reason === "missing checks") report.status = readyReport().status;
  else if (reason === "stale report") report.numbersAsOf = "2026-01-03";
  else if (reason === "wrong person") report.user = { ...report.user, name: "other" };
  else if (reason === "saved week") report.live = false;
  else {
    const entry = report.status?.checks.find((c) => c.id === reason);
    if (entry) entry.state = "open";
  }
  const weekly = vi.spyOn(api, "fetchWeekly").mockResolvedValue(report);
  const reads = strategyReads();
  for (const n of [1, 2]) {
    const { unmount } = render(page(true));
    await waitFor(() => expect(weekly).toHaveBeenCalledTimes(n));
    if (reason === "strategy-run") {
      await screen.findByText("Investment strategy on hold");
      expect(screen.getByLabelText("one-off cost")).toBeTruthy();
    } else {
      await screen.findByText(/Forecast unavailable/);
      expect(screen.queryByLabelText("one-off cost")).toBeNull();
    }
    expect(reads()).toBe(0);
    unmount();
  }
});

it("keeps the previous forecast, marked as earlier, while a new weekly revision is unresolved", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 0, 4, 12));
  history.replaceState(null, "", "#/forecast");
  const state = { running: false, stage: "", done: [], failed: [], revision: "one" };
  const run = vi.spyOn(session, "useSessionRun").mockReturnValue(state);
  vi.spyOn(api, "fetchPlan").mockResolvedValue(plan);
  const weekly = vi.spyOn(api, "fetchWeekly").mockResolvedValueOnce(currentReport());
  const reads = strategyReads();
  const { rerender } = render(page(true));
  await screen.findByLabelText("one-off cost");
  // The strategy read starts in an effect after the forecast paints.
  await waitFor(() => expect(reads()).toBe(1));
  run.mockReturnValue({ ...state, revision: "two" });
  let finish = (_report: ReturnType<typeof currentReport>) => {};
  weekly.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  rerender(page(true));
  await waitFor(() => expect(weekly).toHaveBeenCalledTimes(2));
  expect(screen.getByLabelText("one-off cost")).toBeTruthy();
  expect(document.querySelector("#forecast-strategy")).toBeTruthy();
  expect(document.querySelector(".stale-note")?.textContent).toMatch(/Do not pay, transfer or invest/);
  finish(readyReport());
  await screen.findByText(/The latest forecast check did not pass/);
  expect(screen.getByLabelText("one-off cost")).toBeTruthy();
  expect(document.querySelector("#forecast-strategy")).toBeTruthy();
  expect(document.querySelector(".stale-note")?.textContent).toMatch(/Do not pay, transfer or invest/);
  expect(reads()).toBe(1);
});

it.each(["plan", "strategy"])(
  "redirects #/%s to its focusable Forecast section and keeps a single navigation entry",
  async (id) => {
    history.replaceState(null, "", `#/${id}`);
    render(page());
    const nav = within(screen.getByRole("navigation", { name: "views" }));
    expect(nav.queryByRole("button", { name: /Plan ahead|Investment strategy/ })).toBeNull();
    expect(nav.getByRole("button", { name: /Forecast/ }).getAttribute("aria-current")).toBe("page");
    expect(location.hash).toBe(`#/forecast?section=${id}`);
    await waitFor(() => expect(document.activeElement?.id).toBe(`forecast-${id}`));
    expect(document.querySelectorAll("main figure")).toHaveLength(1);
    if (id === "plan") {
      fireEvent.change(screen.getByLabelText("one-off cost"), { target: { value: "220" } });
      expect(screen.getByText(/Unsaved scenario/)).toBeTruthy();
      expect(document.querySelectorAll("main figure")).toHaveLength(1);
    }
  },
);

it("reuses the monthly plan and marks earlier recommendations while rechecking", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 0, 4, 12));
  history.replaceState(null, "", "#/review");
  const state = { running: false, stage: "", done: [], failed: [], revision: "one" };
  const run = vi.spyOn(session, "useSessionRun").mockReturnValue(state);
  const read = vi.spyOn(api, "fetchPlan").mockResolvedValue(plan);
  const weekly = vi.spyOn(api, "fetchWeekly").mockResolvedValue(currentReport());
  const { rerender } = render(page(true));
  await screen.findByText("Current records loaded.");
  fireEvent.click(screen.getByRole("link", { name: "Cash forecast" }));
  const input = await screen.findByLabelText("one-off cost");
  fireEvent.click(screen.getByRole("link", { name: "Test a spending change" }));
  expect(document.activeElement?.id).toBe("forecast-plan");
  expect(screen.getByRole("button", { name: "Back to Monthly review" })).toBeTruthy();
  expect(read).toHaveBeenCalledTimes(1);
  expect(weekly).toHaveBeenCalledTimes(1);
  fireEvent.change(input, { target: { value: "10" } });
  expect(screen.getByText(/Unsaved scenario/)).toBeTruthy();
  run.mockReturnValue({ ...state, running: true });
  rerender(page(true));
  expect(screen.getByLabelText("one-off cost")).toBeTruthy();
  expect(document.querySelector("#forecast-strategy")).toBeTruthy();
  expect(document.querySelector(".stale-note")?.textContent).toMatch(/Do not pay, transfer or invest/);
  run.mockReturnValue({ ...state, revision: "two" });
  read.mockResolvedValue({ ...plan, headline: { ...plan.headline, investNote: null, investToday: 77.11 } });
  rerender(page(true));
  await screen.findByText(/\$77\.11/);
  expect(screen.queryByText(/Unsaved scenario/)).toBeNull();
  expect(read).toHaveBeenCalledTimes(2);
  expect(weekly).toHaveBeenCalledTimes(2);
});
