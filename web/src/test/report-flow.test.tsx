import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { StrategyReport } from "../types";
import * as session from "../useSessionRun";
import { Strategy } from "../views/Strategy";
import { Weekly } from "../views/Weekly";
import fixture from "./fixture.json";
import { bigReport, check } from "./weeklyBig";
import { readyReport } from "./weeklyTopFixture";

afterEach(() => {
  history.replaceState(null, "", "/");
  vi.useRealTimers();
  vi.restoreAllMocks();
});

function complete() {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-12-22T12:00:00"));
  return readyReport(bigReport());
}

function pending() {
  const data = bigReport();
  data.actions = {
    asOf: "2026-12-01",
    stale: true,
    rows: [{ when: "Today", action: "CANARY proposal", why: "CANARY reason", planB: "CANARY fallback" }],
  };
  const row = { ...data.fiveDay.rows[0], status: "Unknown", cause: "Check dates. Wait for the next update." };
  data.fiveDay = { allVerified: false, rows: [row, { ...row, account: "CANARY second" }] };
  return data;
}

function strategy(): StrategyReport {
  return {
    ...pending(),
    saved: { markdown: "CANARY plan", savedOn: "2026-12-21" },
    sections: Array.from({ length: 9 }, (_, i) => ({
      id: `topic${i}`,
      title: `Topic ${i}`,
      markdown: `CANARY text ${i}`,
    })),
  };
}

it("Strategy exposes the linked heading during loading and all failed checks without stale actions", async () => {
  render(<Strategy user="alex" api={{ load: async () => strategy() }} />);
  expect(screen.getByRole("heading", { name: "Investment strategy" }).id).toBe("forecast-strategy");
  expect(document.querySelectorAll('[aria-busy="true"]')).toHaveLength(1);
  const held = await screen.findByText(/Decisions on hold/);
  const warnings = [...screen.getAllByText(/Second sentence of A/), ...screen.getAllByText(/Wait for the next update/)];
  expect(warnings).toHaveLength(3);
  for (const warning of warnings) {
    expect(warning.closest("details")).toBeNull();
    expect(warning.compareDocumentPosition(held) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  }
  expect(screen.queryByText("CANARY proposal")).toBeNull();
  expect(screen.queryByText("Dated steps")).toBeNull();
});

it("shows the reason and fallback for a current decision only after verified checks", async () => {
  const current = complete();
  const data = { ...strategy(), holds: [], fiveDay: current.fiveDay };
  data.actions = { ...data.actions, asOf: current.today, stale: false };
  render(<Strategy user="alex" api={{ load: async () => data }} />);
  await screen.findByText("CANARY proposal");
  expect(screen.getByText("CANARY reason")).toBeTruthy();
  expect(screen.getByText("CANARY fallback")).toBeTruthy();
});

it.each(["a refresh in progress", "a failed read"])(
  "Strategy dates its verified accounts and actions · %s",
  async (how) => {
    const current = complete();
    const data = { ...strategy(), holds: [], fiveDay: current.fiveDay };
    data.actions = { ...data.actions, asOf: current.today, stale: false };
    const load = vi.fn(async () => data);
    render(<Strategy user="alex" api={{ load }} />);
    await screen.findByRole("list", { name: "Proposed actions" });
    expect(screen.queryByText(/Check again first/)).toBeNull();
    load.mockImplementation(() =>
      how === "a failed read" ? Promise.reject(new Error("CANARY broken")) : new Promise<never>(() => {}),
    );
    fireEvent.click(screen.getByRole("button", { name: "Read again" }));
    await screen.findByRole("list", { name: /^Actions listed at / });
    expect(screen.queryByRole("list", { name: "Proposed actions" })).toBeNull();
    const evidence = document.querySelector("#report-evidence") as HTMLElement;
    expect(evidence.textContent).toContain("at that read");
    expect(evidence.textContent).not.toContain("Verified accounts");
  },
);

it("blocks a current action when an investment hold remains", async () => {
  const current = complete();
  const data = { ...strategy(), fiveDay: current.fiveDay };
  data.actions = { ...data.actions, asOf: current.today, stale: false };
  render(<Strategy user="alex" api={{ load: async () => data }} />);
  await screen.findByText(/Decisions on hold/);
  expect(screen.getByText(/Second sentence of A/)).toBeTruthy();
  expect(screen.queryByText("CANARY proposal")).toBeNull();
});

it.each(["hold", "stale position", "verified"])(
  "Weekly separates verified payments from investment advice · %s",
  async (state) => {
    const data = complete();
    if (state !== "hold") data.holds = [];
    if (state === "stale position") data.fiveDay.rows[0].holdings = "2026-12-16";
    data.actions.rows = ["Today", "Friday"].map((when) => ({ when, action: `CANARY ${when}`, why: "", planB: "" }));
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    await screen.findByText("No action · Test bill");
    if (state === "hold") expect(screen.getByText(/Second sentence of A/)).toBeTruthy();
    for (const label of ["CANARY Today", "CANARY Friday", "Dated steps", "Step 1"]) {
      expect(Boolean(screen.queryByText(label)), label).toBe(state === "verified");
    }
  },
);

it("rejects a strategy for another person before rendering any content", async () => {
  render(<Strategy user="CANARY-other" api={{ load: async () => strategy() }} />);
  await screen.findByText("Could not read the strategy report.");
  expect(screen.queryByText("CANARY plan")).toBeNull();
});

it.each(["Weekly", "Strategy"])("%s shortcuts and picker move focus without changing the route", async (report) => {
  const weekly = report === "Weekly";
  const hash = weekly ? "#/weekly" : "#/strategy";
  history.replaceState(null, "", hash);
  if (weekly) {
    const data = complete();
    render(<Weekly user="alex" api={{ load: async () => data }} />);
  } else render(<Strategy user="alex" api={{ load: async () => strategy() }} />);
  const nav = await screen.findByRole("navigation", { name: "sections of this report" });
  const links = within(nav).getAllByRole("link");
  expect(links.length).toBeLessThanOrEqual(7);
  const picker = within(nav).getByRole("combobox", { name: "Go to section" }) as HTMLSelectElement;
  expect(Array.from(picker.options, (o) => o.value)).toEqual(
    Array.from(document.querySelectorAll(".report-block"), (block) => block.id.replace("report-", "")),
  );
  const target = weekly ? "checked" : "topic8";
  fireEvent.change(picker, { target: { value: target } });
  expect(document.activeElement).toBe(document.getElementById(`report-${target}`));
  expect(picker.value).toBe(target);
  fireEvent.click(links[0]);
  expect(document.activeElement).toBe(document.querySelector(links[0].getAttribute("href") as string));
  expect(links[0].getAttribute("aria-current")).toBe("location");
  expect(location.hash).toBe(hash);
});

it("does not read a payment plan during a live run and keeps the earlier one, marked, in a later run", async () => {
  const data = complete();
  const load = vi.fn(async () => data);
  const run = vi.spyOn(session, "useSessionRun").mockReturnValue(null);
  const view = <Weekly user="alex" api={{ load }} />;
  const { rerender } = render(view);
  const row = screen.getByText("Report data").closest("li");
  expect(screen.getByText("Loading report…").closest("li")).toBe(row);
  expect(row?.querySelector(".report-spin")).toBeTruthy();
  expect(document.querySelectorAll(".report-spin")).toHaveLength(1);
  expect(screen.queryByRole("button", { name: /Refresh/ })).toBeNull();
  run.mockReturnValue({ running: true, stage: "Checking the banks", done: ["Imports"], failed: [] });
  rerender(<Weekly user="alex" api={{ load }} />);
  expect(screen.getByText("Checking the banks")).toBeTruthy();
  expect(load).not.toHaveBeenCalled();
  expect(screen.getByText("Checking the banks").closest("li")).toBe(row);
  expect(row?.querySelector("button,a")).toBeNull();
  expect(row?.textContent).toContain("1 step complete");
  expect(document.querySelector(".report-block")).toBeNull();
  run.mockReturnValue({ running: false, stage: "Finished", done: ["Imports"], failed: [] });
  rerender(<Weekly user="alex" api={{ load }} />);
  await screen.findByText(/^Weekly sync:/);
  expect(load).toHaveBeenCalledTimes(1);
  fireEvent.click(screen.getByRole("button", { name: "Report data" }));
  expect(screen.getByText("Imports · Done")).toBeTruthy();
  run.mockReturnValue({ running: true, stage: "Another check", done: [], failed: [] });
  await act(async () => rerender(<Weekly user="alex" api={{ load }} />));
  expect(document.querySelector(".report-block")).toBeTruthy();
  expect(document.querySelector(".stale-note")?.textContent).toMatch(
    /A check is running\. Do not pay, transfer or invest/,
  );
  expect(screen.queryByText("Do now")).toBeNull();
  expect(screen.getByText("Another check")).toBeTruthy();
});

it("marks prior results and reads again when a whole run fits between two polls", async () => {
  const data = complete();
  const load = vi.fn(async () => data);
  const state = { running: false, stage: "", done: [], failed: [], generation: "first" };
  const run = vi.spyOn(session, "useSessionRun").mockReturnValue(state);
  const { rerender } = render(<Weekly user="alex" api={{ load }} />);
  await screen.findByText(/^Weekly sync:/);
  rerender(<Weekly user="alex" api={{ load }} />);
  expect(load).toHaveBeenCalledTimes(1);
  run.mockReturnValue({ ...state, generation: "second" });
  rerender(<Weekly user="alex" api={{ load }} />);
  expect(document.querySelector(".report-block")).toBeTruthy();
  expect(document.querySelector(".stale-note")?.textContent).toMatch(/Do not pay, transfer or invest/);
  await screen.findByText(/^Weekly sync:/);
  expect(load).toHaveBeenCalledTimes(2);
  expect(load).toHaveBeenLastCalledWith("alex", undefined, undefined, expect.any(AbortSignal));
});

it("separates sync issues from completed reads and shows the open count first", async () => {
  const data = complete();
  data.status = bigReport().status;
  vi.spyOn(session, "useSessionRun").mockReturnValue({
    running: false,
    stage: "",
    done: ["Imports"],
    failed: ["Reminders and calendar"],
  });
  render(<Weekly user="alex" api={{ load: async () => data }} />);
  const progress = await screen.findByText("30 of 32 checks passed · 2 open");
  expect(progress.closest(".session-timeline")?.textContent).toContain("Automatic sync unverified");
  expect(screen.getByRole("link", { name: "Cash forecast" }).getAttribute("href")).toBe("#/forecast");
  expect(screen.getByRole("link", { name: "Monthly review" }).getAttribute("href")).toBe("#/review");
  fireEvent.click(screen.getByRole("button", { name: "Investment strategy" }));
  expect(screen.getByRole("heading", { name: "Investment checks" })).toBeTruthy();
  expect(document.getElementById("report-payments")).toBeNull();
});

it.each([
  ["forecast-run", "Forecast", "Cash forecast"],
  ["strategy-run", "Investment strategy", "Investment strategy"],
])("holds the %s result when either its check or the live read failed", async (id, stage, label) => {
  const data = complete();
  data.holds = [];
  data.status = bigReport().status;
  data.status?.checks.push(check(id, "open"));
  const run = vi.spyOn(session, "useSessionRun").mockReturnValue(undefined);
  const load = async () => data;
  const { rerender } = render(<Weekly user="alex" api={{ load }} />);
  await screen.findByRole("button", { name: "Questions" });
  expect(screen.getByText(label).closest("li")?.textContent).toContain("On hold");
  data.status?.checks.pop();
  run.mockReturnValue({ running: false, stage: "", done: [], failed: [stage] });
  rerender(<Weekly user="alex" api={{ load }} />);
  expect(screen.queryByRole("link", { name: label })).toBeNull();
  await screen.findByRole("button", { name: "Questions" });
  expect(screen.getByText(label).closest("li")?.textContent).toContain("On hold");
  run.mockReturnValue(undefined);
  rerender(<Weekly user="alex" api={{ load }} />);
  expect((await screen.findByRole("link", { name: label })).closest("li")?.textContent).toContain("Done");
});

it("loads a linked week, tracks hash changes and preserves other options when switching weeks", async () => {
  const past = "2026-12-13";
  const current = "2026-12-20";
  history.replaceState(null, "", `#/weekly?from=review&week=${past}`);
  const data = complete();
  const load = async (_: string, week?: string) => ({
    ...data,
    week: week ?? current,
    weeks: [current, past],
    live: !week,
  });
  render(<Weekly user="alex" api={{ load }} />);
  // Select as soon as the control appears, before a passive effect can save the weeks.
  const picker = await new Promise<HTMLSelectElement>((resolve) => {
    const watch = new MutationObserver(() => {
      const menu = screen.queryByLabelText("week");
      if (menu instanceof HTMLSelectElement) {
        watch.disconnect();
        resolve(menu);
      }
    });
    watch.observe(document.body, { childList: true, subtree: true });
  });
  picker.focus();
  expect(picker.value).toBe(past);
  expect(screen.queryByText("Hold A.")).toBeNull();
  fireEvent.change(picker, { target: { value: current } });
  await screen.findByText(/^Weekly sync:/);
  expect(location.hash).toBe("#/weekly?from=review");
  expect(document.activeElement === picker).toBe(true);
  fireEvent.change(picker, { target: { value: past } });
  await waitFor(() => expect(location.hash).toBe(`#/weekly?from=review&week=${past}`));
  await screen.findByText(/Live numbers are not kept/);
  history.replaceState(null, "", "#/weekly?week=2026-02-31");
  fireEvent(window, new Event("hashchange"));
  await screen.findByText(/^Weekly sync:/);
  expect(picker.value).toBe(current);
});

it("never presents a once-live copy of an archived week during a slow or failed read", async () => {
  const week = "2026-12-13";
  const report = bigReport({ week, weeks: ["2026-12-20", week], live: true });
  history.replaceState(null, "", `#/weekly?week=${week}`);
  let fail!: () => void;
  const load = new Promise<never>((_, reject) => {
    fail = () => reject(new Error("CANARY unavailable"));
  });
  render(
    <Weekly
      user="alex"
      api={{
        text: async () => ({ ...report, live: false }),
        load: () => load,
      }}
    />,
  );
  await screen.findByLabelText("week");
  expect(document.getElementById("report-payments")).toBeNull();
  await act(async () => fail());
  await screen.findByRole("button", { name: "Try again" });
  expect(document.getElementById("report-payments")).toBeNull();
  expect(document.getElementById("report-today")).toBeNull();
});

it("retains the week picker across early previews for the same person only", async () => {
  const weeks = ["2026-12-20", "2026-12-13"];
  const api = {
    load: () => new Promise<never>(() => {}),
    text: (user: string, week?: string) =>
      user === "alex" && !week ? Promise.resolve(bigReport({ weeks })) : new Promise<never>(() => {}),
  };
  const { rerender } = render(<Weekly user="alex" api={api} />);
  const picker = await screen.findByLabelText("week");
  picker.focus();
  fireEvent.change(picker, { target: { value: weeks[1] } });
  expect(screen.queryByLabelText("week")).toBe(picker);
  expect(document.activeElement === picker).toBe(true);
  rerender(<Weekly user="CANARY" api={api} />);
  expect(screen.queryByLabelText("week")).toBeNull();
});

it("prints all Strategy evidence and restores folds, including those already open", async () => {
  const data = { ...strategy(), fiveDay: bigReport().fiveDay };
  data.sections[0].markdown = "## Evidence\n\n- **Evidence:**\n  - `test` (estimate) CANARY assumption.";
  const { container } = render(<Strategy user="alex" api={{ load: async () => data }} />);
  await screen.findByText("CANARY plan");
  expect(screen.getByText(/CANARY assumption/).closest("details")).toBeTruthy();
  const folds = [...container.querySelectorAll("details")];
  expect(folds.length).toBeGreaterThan(1);
  folds[0].open = true;
  fireEvent(window, new Event("beforeprint"));
  expect(folds.every((fold) => fold.open)).toBe(true);
  fireEvent(window, new Event("afterprint"));
  expect(folds.filter((fold) => fold.open)).toEqual([folds[0]]);
});

it("folds dated sources while preserving the surrounding risks and missing data", async () => {
  const data = strategy();
  data.sections = [
    {
      id: "invest_plan",
      title: "Proposed moves",
      markdown: [
        "## Proposed moves",
        "- **Risk:** CANARY timing.",
        "- **Evidence:**",
        "  - `canary` (estimate) CANARY assumption.",
        "",
        "## What the plan does not know",
        "",
        "CANARY unknown.",
      ].join("\n"),
    },
    {
      id: "net_total",
      title: "Net total",
      markdown: [
        "## Net total",
        "<details><summary>Each source</summary>",
        "",
        "| Source | Part |",
        "|---|---|",
        "| CANARY source | CANARY part |",
        "",
        "</details>",
        "",
        "CANARY missing.",
      ].join("\n"),
    },
  ];
  render(<Strategy user="alex" api={{ load: async () => data }} />);
  await screen.findByText("CANARY plan");
  expect(screen.getByText(/CANARY assumption/).closest("details")?.open).toBe(false);
  expect(screen.getByText("CANARY source").closest("details")?.open).toBe(false);
  for (const item of [/CANARY timing/, /What the plan does not know/, /CANARY unknown/, /CANARY missing/]) {
    expect(screen.getByText(item).closest("details")).toBeNull();
  }
});

it("does not hide a stale position behind a verified label", async () => {
  const current = complete();
  const data = { ...strategy(), holds: [], fiveDay: current.fiveDay };
  data.actions = { ...data.actions, asOf: current.today, stale: false };
  data.fiveDay.rows[0].holdings = "2026-12-16";
  data.fiveDay.rows[1].holdings = "2026-12-17";
  render(<Strategy user="alex" api={{ load: async () => data }} />);
  await screen.findByText("CANARY plan");
  expect(screen.getByText(data.fiveDay.rows[0].account).closest("details")).toBeNull();
  expect(screen.getByText(data.fiveDay.rows[1].account).closest("details")?.open).toBe(false);
  expect(screen.getByText("Outdated").closest("details")).toBeNull();
  expect(screen.queryByText("CANARY proposal")).toBeNull();
});

it("shows only the week picker from late profile text", async () => {
  const data = complete();
  let finish!: () => void;
  render(
    <Weekly
      user="alex"
      api={{
        load: async () => data,
        text: () =>
          new Promise((resolve) => {
            finish = () => resolve(pending());
          }),
      }}
    />,
  );
  await screen.findByText(/^Weekly sync:/);
  await act(async () => finish());
  expect(screen.queryByText("CANARY proposal")).toBeNull();
  expect(screen.getByText(/^Weekly sync:/)).toBeTruthy();
});

it("keeps comparisons separate from current decisions and warnings", async () => {
  const data = strategy();
  data.sections = [
    {
      id: "invest",
      title: "Fund choices",
      markdown: "## Fund choices\n\n**Where each asset goes:**\n- CANARY example\n\nCANARY missing quote.",
    },
    {
      id: "invest_plan",
      title: "Moves",
      markdown: "## Moves\n\n| # | Move | Task |\n|---|---|---|\n| 1 | CANARY comparison | no |\n\nCANARY risk.",
    },
  ];
  render(<Strategy user="alex" api={{ load: async () => data }} />);
  await screen.findByText("CANARY plan");
  expect(screen.getByText("CANARY example").closest("details")?.open).toBe(false);
  expect(screen.getByText("CANARY comparison").closest("details")?.open).toBe(false);
  expect(screen.getByText("CANARY missing quote.").closest("details")).toBeNull();
  expect(screen.getByText("CANARY risk.").closest("details")).toBeNull();
  const warnings = screen.getAllByText(/Check the forecast limit/);
  expect(warnings).toHaveLength(2);
  for (const warning of warnings) expect(warning.closest("details")).toBeNull();
});

it("shows only the profile notes on an initial failure and a failed retry", async () => {
  const data = complete();
  data.notes.today = ["CANARY private note"];
  render(
    <Weekly
      user="alex"
      api={{
        load: async () => {
          throw new Error("Read failed");
        },
        text: async () => data,
      }}
    />,
  );
  const retry = await screen.findByRole("button", { name: "Try again" });
  await screen.findByText("CANARY private note");
  expect(document.getElementById("report-payments")).toBeNull();
  fireEvent.click(retry);
  await screen.findByRole("button", { name: "Try again" });
  expect(document.getElementById("report-payments")).toBeNull();
  expect(screen.getByText("CANARY private note")).toBeTruthy();
});

it("groups the fourteen released weekly destinations without hiding a section", async () => {
  const data = complete();
  render(<Weekly user="alex" api={{ load: async () => data }} />);
  const picker = await screen.findByLabelText("Go to section");
  const groups = Array.from(picker.querySelectorAll("optgroup"));
  expect(groups.length).toBeGreaterThan(1);
  expect(groups.length).toBeLessThanOrEqual(7);
  expect(groups.flatMap((g) => Array.from(g.querySelectorAll("option")))).toHaveLength(14);
});

it("keeps the old strategy, marked, through a refresh, a failure and a retry", async () => {
  const report = strategy();
  report.headline = fixture.plan.headline as StrategyReport["headline"];
  report.sections = [{ id: "reserve", title: "Reserve", markdown: "## Reserve\n\nCANARY reserve" }];
  const reserve = () => document.getElementById("report-reserve")?.textContent;
  let attempt = 0;
  let resolveRetry = (_result: StrategyReport) => {};
  const retry = new Promise<StrategyReport>((resolve) => {
    resolveRetry = resolve;
  });
  render(
    <Strategy
      user="alex"
      api={{
        load: async () => {
          attempt += 1;
          if (attempt === 1) return report;
          if (attempt === 2) throw new Error("CANARY unavailable");
          return retry;
        },
      }}
    />,
  );
  await screen.findByText("CANARY plan");
  fireEvent.click(screen.getByRole("button", { name: "Read again" }));
  await screen.findByText("Could not read the strategy report.", { exact: false });
  const kept = () => {
    expect(reserve()).toMatch(/Cash limit today: \$[1-9]/);
    expect(screen.getByText("CANARY plan")).toBeTruthy();
    expect(document.querySelector(".stale-note")?.textContent).toMatch(/Do not pay, transfer or invest/);
    expect(screen.queryByRole("heading", { name: "What to do" })).toBeNull();
  };
  kept();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  kept();
  await act(async () => resolveRetry(report));
  expect(reserve()).toMatch(/Cash limit today: \$[1-9]/);
  expect(screen.getByText("CANARY plan")).toBeTruthy();
});

it("keeps every result, marked as earlier, while refreshing, after a failure and on retry", async () => {
  const data = complete();
  data.holds = [];
  data.actions.rows.push({ when: "Friday", action: "CANARY later", why: "", planB: "" });
  let calls = 0;
  let finish!: (value: typeof data) => void;
  const retry = new Promise<typeof data>((resolve) => {
    finish = resolve;
  });
  render(
    <Weekly
      user="alex"
      api={{
        load: async () => {
          if (++calls === 1) return data;
          if (calls === 2) throw new Error("CANARY unavailable");
          return retry;
        },
      }}
    />,
  );
  await screen.findByText("CANARY later");
  const kept = () => {
    expect(screen.getByText("CANARY later")).toBeTruthy();
    expect(document.getElementById("report-forecast")?.textContent).toContain("Cash limit today");
    expect(document.querySelector(".stale-note")?.textContent).toMatch(/Do not pay, transfer or invest/);
    expect(screen.queryByText("Do now")).toBeNull();
  };
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  kept();
  const button = await screen.findByRole("button", { name: "Try again" });
  kept();
  fireEvent.click(button);
  kept();
  await act(async () => finish(data));
  expect(screen.getByText("CANARY later")).toBeTruthy();
  expect(document.getElementById("report-forecast")?.textContent).toContain("Cash limit today");
});
