import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { Shell, VIEWS } from "../App";
import * as api from "../api";
import type { Action, Plan, UserSummary } from "../types";
import * as session from "../useSessionRun";
import { Actions } from "../views/Actions";
import fixture from "./fixture.json";
import { check, weeklyData } from "./weeklyTopFixture";

const plan = fixture.plan as unknown as Plan;
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.useRealTimers();
  history.replaceState(null, "", "/");
});

function readyReview(data: Plan) {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 0, 4, 12));
  const report = weeklyData([check("card-sign", "Downloads", "pass")]);
  report.actions.payments = [
    { status: "No action", subject: "Test", asOf: report.today, next: "Checked", evidence: "Test bill" },
  ];
  vi.spyOn(session, "useSessionRun").mockReturnValue(undefined);
  vi.spyOn(api, "fetchWeekly").mockResolvedValue(report);
  vi.spyOn(api, "fetchPlan").mockResolvedValue(data);
  return open("review", data);
}

function pendingReview() {
  vi.spyOn(session, "useSessionRun").mockReturnValue(undefined);
  vi.spyOn(api, "fetchPlan").mockResolvedValue(plan);
  vi.spyOn(api, "fetchWeekly").mockReturnValue(new Promise(() => {}));
}

function open(view: string, data = plan) {
  history.replaceState(null, "", `#/${view}`);
  render(
    <Shell plan={data} users={fixture.users as UserSummary[]} user="alex" setUser={() => {}} initialView={view} />,
  );
  return within(screen.getByRole("main"));
}

it("opens the weekly, monthly and investment reviews directly from home", () => {
  const home = open("overview");
  for (const path of ["weekly", "review", "forecast?section=strategy"]) {
    expect(home.getAllByRole("link").some((a) => a.getAttribute("href") === `#/${path}`)).toBe(true);
  }
});

it("links every monthly step to existing evidence, keeping signals ahead of the checklist", async () => {
  const sections = plan.sections.map((s) =>
    s.id !== "review" ? s : { ...s, markdown: `${s.markdown}\n\n**Signals this month:**\n- Verify CANARY\n` },
  );
  const main = readyReview({ ...plan, sections });
  const list = main.getByRole("list", { name: "Monthly checks" });
  expect(within(list).getAllByRole("listitem")).toHaveLength(8);
  for (const li of within(list).getAllByRole("listitem")) {
    const link = within(li).getByRole("link");
    expect(VIEWS.some((v) => link.getAttribute("href")?.split("?")[0] === `#/${v.id}`)).toBe(true);
  }
  expect(
    (await main.findByText(/Verify CANARY/)).compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy();
  expect(main.getByText(/Next review/)).toBeTruthy();
  expect(main.queryByText(/invest cash above the reserve/i)).toBeNull();
  expect(main.queryByText(/bin\/cashcast import/i)).toBeNull();
  expect(main.getByRole("link", { name: "Investment strategy" }).getAttribute("href")).toBe(
    "#/forecast?section=strategy",
  );
});

it("shows the forecast limit before describing reserve surplus and never promises the full surplus", () => {
  const main = open("reserve");
  const source = main.getByRole("heading", { name: "Cash & investing" }).parentElement?.parentElement;
  expect(source?.textContent).toMatch(/Cash limit today[\s\S]*Emergency fund/);
  expect(source?.textContent).not.toMatch(/can be invested|Invest anything above/);
  expect(source?.textContent).toMatch(/forecast keeps/);
});

it("keeps additional instructions when the review format changes", async () => {
  const sections = [
    {
      id: "review",
      title: "Monthly review",
      markdown: "## Review\n\n1. Verify the CANARY receipt.\n\nKeep this note.",
    },
  ];
  const main = readyReview({ ...plan, sections });
  expect(await main.findByText(/Verify the CANARY/)).toBeTruthy();
  expect(main.getByText(/Keep this note/)).toBeTruthy();
});

it("uses real history entries, restores the originating page and closes More with Escape", () => {
  const main = open("review");
  fireEvent.click(screen.getByRole("button", { name: "More" }));
  fireEvent.keyDown(window, { key: "Escape" });
  expect(screen.getByRole("button", { name: "More" }).getAttribute("aria-expanded")).toBe("false");
  const before = history.length;
  fireEvent.click(main.getByRole("link", { name: "Budget" }));
  expect(location.hash).toBe("#/budget");
  expect(history.length).toBeGreaterThan(before);
  expect(main.getByRole("button", { name: "Back to Monthly review" })).toBeTruthy();
});

it("keeps a missing forecast limit unknown even if the reserve looks positive", () => {
  const main = open("reserve", {
    ...plan,
    headline: { ...plan.headline, investNote: "Source missing", investToday: null },
  });
  expect(main.getByText(/Cash limit today: unknown/)).toBeTruthy();
  expect(main.getByText(/Source missing/)).toBeTruthy();
  expect(main.queryByText(/can be invested/)).toBeNull();
});

it("restores reserve reference folds after printing", () => {
  open("reserve");
  const folds = Array.from(document.querySelectorAll<HTMLDetailsElement>("details.print-detail"));
  expect(folds.length).toBe(2);
  folds[0].open = true;
  window.dispatchEvent(new Event("beforeprint"));
  expect(folds.every((fold) => fold.open)).toBe(true);
  window.dispatchEvent(new Event("afterprint"));
  expect(folds.map((fold) => fold.open)).toEqual([true, false]);
});

it("can narrow the full catalog to session commands without running one", async () => {
  const run = vi.fn();
  render(<Actions user="alex" api={{ list: async () => fixture.actions as unknown as Action[], run }} />);
  await screen.findByText("Run optimize");
  fireEvent.click(screen.getByRole("button", { name: "Review commands" }));
  expect(screen.getByText("weekly", { selector: "strong" })).toBeTruthy();
  expect(screen.getByText("review", { selector: "strong" })).toBeTruthy();
  expect(screen.queryByText("Run optimize")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "All commands" }));
  expect(screen.getByText("Run optimize")).toBeTruthy();
  expect(run).not.toHaveBeenCalled();
});

it("returns focus to the exact monthly step when two steps share a page", async () => {
  const main = open("review");
  fireEvent.click(main.getByRole("link", { name: "Credit" }));
  fireEvent.click(main.getByRole("button", { name: "Back to Monthly review" }));
  const credit = await main.findByRole("link", { name: "Credit" });
  expect(document.activeElement?.textContent).toBe(credit.textContent);
});

it("keeps explicit monthly marks across evidence visits and lets the reader undo one", async () => {
  const main = open("review");
  const marks = () => main.getAllByRole("checkbox") as HTMLInputElement[];
  expect(marks()).toHaveLength(8);
  fireEvent.click(main.getByRole("checkbox", { name: "Import reviewed" }));
  expect(main.getByText("7 of 8 left to review")).toBeTruthy();
  fireEvent.click(main.getByRole("link", { name: "Budget" }));
  fireEvent.click(main.getByRole("button", { name: "Back to Monthly review" }));
  await main.findByRole("list", { name: "Monthly checks" });
  expect(marks().filter((mark) => mark.checked)).toEqual([marks()[0]]);
  for (const mark of marks().slice(1)) fireEvent.click(mark);
  expect(main.getByText("All 8 steps reviewed")).toBeTruthy();
  fireEvent.click(marks()[0]);
  expect(main.getByText("1 of 8 left to review")).toBeTruthy();
});

it("clears monthly marks when the plan changes", () => {
  pendingReview();
  const shell = (data: Plan) => (
    <Shell
      plan={data}
      users={fixture.users as UserSummary[]}
      user={data.user.name}
      setUser={() => {}}
      initialView="review"
    />
  );
  const { rerender } = render(shell(plan));
  fireEvent.click(screen.getByRole("checkbox", { name: "Import reviewed" }));
  rerender(shell({ ...plan, user: { ...plan.user, name: "CANARY" } }));
  expect(screen.getByText("8 of 8 left to review")).toBeTruthy();
});

it("asks for verification instead of treating monthly statements and bank fees as verified", async () => {
  const review = readyReview(plan);
  expect(await review.findByText(/Check that every card/)).toBeTruthy();
  expect(review.getByText(/Check that no monthly fee/)).toBeTruthy();
});

it.each(["overview", "reserve", "plan"])("keeps the exact investment limit in %s", (view) => {
  const page = open(view, { ...plan, headline: { ...plan.headline, investToday: 73.81, investNote: null } });
  expect(page.getByText(/\$73\.81/)).toBeTruthy();
});

it("keeps a deep link intact when the current view is selected again", () => {
  pendingReview();
  open("review");
  history.replaceState(null, "", "#/review?step=statements");
  fireEvent.click(screen.getByRole("button", { name: "Monthly review" }));
  expect(location.hash).toBe("#/review?step=statements");
});

it("never revives the pre-forecast offer in printed or expanded comparisons", () => {
  const main = open("reserve", {
    ...plan,
    headline: { ...plan.headline, investToday: null, investNote: "Source missing" },
  });
  window.dispatchEvent(new Event("beforeprint"));
  const text = main.getByRole("heading", { name: "Cash & investing" }).parentElement?.parentElement?.textContent ?? "";
  expect(text.match(/Cash limit today/g)).toHaveLength(1);
  expect(text).not.toMatch(/do move 1|Move \$[\d,.]+ above your reserve|Forecast to invest by [^:]+: \$/);
  expect(text).not.toContain("put up to");
  expect(text).toContain("first home");
  expect(text).toContain("Question any move");
  window.dispatchEvent(new Event("afterprint"));
});

it.each(["overview", "plan"])("pairs today's ceiling on %s with a link to check holds", (view) => {
  const page = open(view);
  expect(page.getByRole("link", { name: /Check investment holds/i }).getAttribute("href")).toBe(
    "#/forecast?section=strategy",
  );
});

it("does not infer a shortfall from missing pay", () => {
  const page = open("overview");
  expect(page.getByText(/No pay in the forecast/).textContent).not.toContain("looks short");
});

it("marks More when the active route is outside the bottom tabs", () => {
  open("holdings");
  expect(screen.getByRole("button", { name: "More" }).getAttribute("aria-current")).toBe("location");
});

it.each(["overview", "plan"])("presents a cash ceiling next to the holds check on %s", (view) => {
  const page = open(view, { ...plan, headline: { ...plan.headline, investToday: 73.81 } });
  const link = page.getByRole("link", { name: /Check investment holds/i });
  const context = link.closest(".card, p")?.textContent;
  expect(context).toContain("Cash limit today");
  expect(context).toContain("$73.81");
  expect(page.queryByText(/Can invest today/)).toBeNull();
});

it("shows only a threshold when cash evidence is missing", () => {
  const netTotal = plan.netTotal;
  if (!netTotal) throw new Error("Expected a synthetic net total");
  const page = open("overview", {
    ...plan,
    headline: { ...plan.headline, investNote: "CANARY missing", investToday: null, investAbove: 93 },
    netTotal: { ...netTotal, ranked: [{ ...netTotal.ranked[0], title: "Invest CANARY now", netEffect: 40 }] },
  });
  expect(page.getByText("Reserve threshold").parentElement?.textContent).toContain("$93");
  expect(page.getByText("Cash limit today").parentElement?.textContent).toContain("unknown");
  expect(page.queryByText(/Invest cash above|Invest CANARY now|Best next step/)).toBeNull();
  expect(page.getByText(/CANARY missing/)).toBeTruthy();
});

it.each([false, true])("reports a floor gap only for a month below the floor (below = %s)", (below) => {
  const floor = 200;
  const row = { ...plan.forecast[0], income: 0, end: floor - (below ? 1 : 0) };
  const page = open("overview", {
    ...plan,
    forecast: [row],
    headline: { ...plan.headline, forecastFloor: floor, lowestMonthEnd: row.end, lowestMonth: row.month },
  });
  const message = page.getByText(/No pay in the forecast/);
  expect(message.textContent?.includes("below the cash floor")).toBe(below);
});

it.each([
  ["net", "Net total", "net_total"],
  ["reserve", "Cash & investing", "reserve"],
  ["tax", "Tax", "tax"],
])("strategy duplicates stay out of navigation while #/%s opens its details", (id, label, section) => {
  const sections = plan.sections.map((s) =>
    s.id === section ? { ...s, markdown: `${s.markdown}\n\nCANARY detail` } : s,
  );
  const main = open(id, { ...plan, sections });
  const nav = within(screen.getByRole("navigation", { name: "views" }));
  expect(nav.queryByRole("button", { name: label })).toBeNull();
  expect(nav.getByRole("button", { name: "Forecast" }).getAttribute("aria-current")).toBe("location");
  expect(main.getByRole("heading", { level: 2, name: label })).toBeTruthy();
  expect(main.getByText("CANARY detail")).toBeTruthy();
});

it.each(["net", "reserve", "tax", "cashback", "credit", "payments", "budget", "alternatives"])(
  "section lead explains the decision and links to the next step on %s",
  (id) => {
    open(id);
    const head = document.querySelector("main .page-head");
    expect(head?.querySelector(".lead")?.textContent).toMatch(/\?$/);
    const target = head?.querySelector("a")?.getAttribute("href");
    expect(VIEWS.some((v) => target?.split("?")[0] === `#/${v.id}`)).toBe(true);
  },
);
