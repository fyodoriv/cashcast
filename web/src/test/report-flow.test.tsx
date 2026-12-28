import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import type { StrategyReport } from "../types";
import { Strategy } from "../views/Strategy";
import { Weekly } from "../views/Weekly";
import fixture from "./fixture.json";
import { bigReport } from "./weeklyBig";

afterEach(() => history.replaceState(null, "", "/"));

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

it.each(["Weekly", "Strategy"])("%s puts every hold and failed check before actions", async (report) => {
  if (report === "Weekly") render(<Weekly user="alex" api={{ load: async () => pending() }} />);
  else render(<Strategy user="alex" api={{ load: async () => strategy() }} />);
  const proposal = await screen.findByText("CANARY proposal");
  const holds = screen.getAllByText(/Second sentence of A/);
  const causes = screen.queryAllByText(/Wait for the next update/);
  expect(holds).toHaveLength(1);
  expect(causes).toHaveLength(2);
  for (const warning of [...holds, ...causes, screen.getByText(/not today/)]) {
    expect(warning.closest("details")).toBeNull();
    expect(warning.compareDocumentPosition(proposal) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  }
  const archived = proposal.closest("details");
  expect(archived?.open).toBe(false);
  expect(screen.getByText("CANARY reason").closest("details")).toBe(archived);
  expect(screen.getByText("CANARY fallback").closest("details")).toBe(archived);
});

it.each(["Weekly", "Strategy"])("%s shortcuts and picker move focus without changing the route", async (report) => {
  const weekly = report === "Weekly";
  const hash = weekly ? "#/weekly" : "#/strategy";
  history.replaceState(null, "", hash);
  if (weekly) render(<Weekly user="alex" api={{ load: async () => pending() }} />);
  else render(<Strategy user="alex" api={{ load: async () => strategy() }} />);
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

it("keeps Today in place from early text to the live read and shows pending checks", async () => {
  const data = pending();
  let done!: (report: typeof data) => void;
  const { today: date, week, weeks, live, notes, actions, holds, calendar } = data;
  render(
    <Weekly
      user="alex"
      api={{
        load: () =>
          new Promise((resolve) => {
            done = resolve;
          }),
        text: async () => ({ today: date, week, weeks, live, notes, actions, holds, calendar }),
      }}
    />,
  );
  await screen.findByText("CANARY proposal");
  const today = document.getElementById("report-today");
  expect(today?.textContent).toContain("Account checks are pending");
  expect(today?.textContent).toContain("Hold A");
  done(data);
  await screen.findByText(/^Weekly sync:/);
  expect(document.getElementById("report-today")).toBe(today);
  expect(today?.textContent).not.toContain("Account checks are pending");
});

it("loads a linked week, tracks hash changes and preserves other options when switching weeks", async () => {
  const past = "2026-12-13";
  const current = "2026-12-20";
  history.replaceState(null, "", `#/weekly?from=review&week=${past}`);
  const load = async (_: string, week?: string) =>
    bigReport({ week: week ?? current, weeks: [current, past], live: !week });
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
        kept: async () => ({ report, kept: { older: true, readAt: "2026-12-13T09:00:00Z" } }),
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
  const { container } = render(<Strategy user="alex" api={{ load: async () => data }} />);
  await screen.findByText("CANARY plan");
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
  const data = strategy();
  data.fiveDay = bigReport().fiveDay;
  data.fiveDay.rows[0].holdings = "2026-12-16";
  data.fiveDay.rows[1].holdings = "2026-12-17";
  render(<Strategy user="alex" api={{ load: async () => data }} />);
  await screen.findByText("CANARY plan");
  expect(screen.getByText(data.fiveDay.rows[0].account).closest("details")).toBeNull();
  expect(screen.getByText(data.fiveDay.rows[1].account).closest("details")?.open).toBe(false);
  expect(screen.getByText("Outdated").closest("details")).toBeNull();
});

it("does not label a finished read as stale if the older report arrives last", async () => {
  const data = pending();
  let finish!: () => void;
  render(
    <Weekly
      user="alex"
      api={{
        load: async () => data,
        kept: () =>
          new Promise((resolve) => {
            finish = () => resolve({ report: bigReport(), kept: { readAt: "2026-12-20T09:00:00Z", older: true } });
          }),
      }}
    />,
  );
  await screen.findByText("CANARY proposal");
  await act(async () => finish());
  await screen.findByText("CANARY proposal");
  expect(screen.queryByText(/Older data/)).toBeNull();
  expect(screen.queryByText(/not now/)).toBeNull();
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

it.each(["text first", "kept first"])(
  "keeps current holds and actions through an older preview and failed retries (%s)",
  async (order) => {
    const { today, week, weeks, live, notes, actions, calendar } = pending();
    const text = {
      today,
      week,
      weeks,
      live,
      notes,
      actions,
      calendar,
      holds: [{ title: "CANARY hold", text: "Wait for current dates." }],
    };
    const cached = bigReport({
      holds: [],
      actions: {
        asOf: today,
        stale: false,
        rows: [{ when: "Today", action: "CANARY old action", why: "", planB: "" }],
      },
    });
    cached.calendar[0].action = "CANARY old step";
    let giveText!: () => void;
    let giveSaved!: () => void;
    let fail!: () => void;
    const { container } = render(
      <Weekly
        user="alex"
        api={{
          load: () =>
            new Promise((_, reject) => {
              fail = () => reject(new Error("CANARY failed read"));
            }),
          text: () =>
            new Promise((resolve) => {
              giveText = () => resolve(text);
            }),
          kept: () =>
            new Promise((resolve) => {
              giveSaved = () => resolve({ report: cached, kept: { older: true, readAt: "2026-12-20T09:00:00Z" } });
            }),
        }}
      />,
    );
    if (order === "text first") {
      await act(async () => giveText());
      expect(screen.getByText(/CANARY hold/)).toBeTruthy();
      await act(async () => giveSaved());
    } else {
      await act(async () => giveSaved());
      await act(async () => giveText());
    }
    const assertCurrent = () => {
      expect(container.textContent).toContain("CANARY hold");
      expect(container.textContent).toContain("CANARY proposal");
      expect(container.textContent).not.toContain("CANARY old action");
      expect(container.textContent).not.toContain("CANARY old step");
      expect(document.getElementById("report-today")?.textContent).toMatch(
        /account checks (are pending|are outdated|did not refresh)/i,
      );
    };
    assertCurrent();
    await act(async () => fail());
    expect(screen.getByText(/CANARY failed read/)).toBeTruthy();
    assertCurrent();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await act(async () => fail());
    assertCurrent();
  },
);

it("groups the fourteen weekly destinations without hiding a section", async () => {
  render(<Weekly user="alex" api={{ load: async () => pending() }} />);
  const picker = await screen.findByLabelText("Go to section");
  const groups = Array.from(picker.querySelectorAll("optgroup"));
  expect(groups.length).toBeGreaterThan(1);
  expect(groups.length).toBeLessThanOrEqual(7);
  expect(groups.flatMap((g) => Array.from(g.querySelectorAll("option")))).toHaveLength(14);
});

it("keeps the old strategy labelled as stale until a successful retry", async () => {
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
  await screen.findByText("CANARY proposal");
  fireEvent.click(screen.getByRole("button", { name: "Read again" }));
  const alert = await screen.findByText(/Wait for a successful read before acting/);
  expect(reserve()).toContain("Previous cash limit");
  expect(reserve()).not.toContain("Cash limit today");
  expect(
    alert.compareDocumentPosition(screen.getByText("CANARY proposal")) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Read again" }));
  expect(screen.getByText(/Wait for a successful read before acting/)).toBeTruthy();
  expect(screen.getByText(/Previous actions/)).toBeTruthy();
  expect(reserve()).toContain("Previous cash limit");
  await act(async () => resolveRetry(report));
  expect(reserve()).toMatch(/Cash limit today: \$[1-9]/);
  await waitFor(() => expect(screen.queryByText(/Wait for a successful read before acting/)).toBeNull());
  expect(screen.queryByText(/Previous actions/)).toBeNull();
});

it("marks retained weekly actions and forecast at both jump targets until a successful retry", async () => {
  const data = pending();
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
  const block = (id: string) => document.getElementById(`report-${id}`)?.textContent;
  expect(block("rest")).toContain("not today");
  expect(block("forecast")).toContain("Cash limit today");
  const refresh = () => fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  refresh();
  await waitFor(() => expect(block("rest")).toContain("did not refresh"));
  expect(block("forecast")).toContain("Previous cash limit");
  expect(block("forecast")).not.toContain("Cash limit today");
  refresh();
  expect(block("rest")).toContain("pending");
  expect(block("forecast")).toContain("Previous cash limit");
  await act(async () => finish({ ...data, actions: { ...data.actions, stale: false } }));
  expect(block("rest")).not.toMatch(/not today|pending|did not refresh/);
  expect(block("forecast")).toContain("Cash limit today");
  expect(block("forecast")).not.toContain("Previous cash limit");
});

it("keeps a recent weekly preview labelled through the first failed load and retry", async () => {
  const data = pending();
  let calls = 0;
  let finish!: (value: typeof data) => void;
  const retry = new Promise<typeof data>((resolve) => {
    finish = resolve;
  });
  render(
    <Weekly
      user="alex"
      api={{
        kept: async () => ({ report: data, kept: { readAt: "2026-12-21T09:00:00Z", older: false } }),
        load: async () => {
          if (++calls === 1) throw new Error("CANARY offline");
          return retry;
        },
      }}
    />,
  );
  const forecast = () => document.getElementById("report-forecast")?.textContent;
  await screen.findByText("CANARY proposal");
  await waitFor(() => expect(forecast()).toContain("Previous cash limit"));
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(forecast()).toContain("Previous cash limit");
  expect(document.getElementById("report-rest")?.textContent).toContain("pending");
  await act(async () => finish(data));
  expect(forecast()).toContain("Cash limit today");
});
