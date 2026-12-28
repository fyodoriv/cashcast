import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Weekly as WeeklyData } from "../types";
import {
  BudgetsSection,
  CardsSection,
  CheckedSection,
  ForecastSection,
  InvestingSection,
  MoneyWizSection,
  OpenItemsSection,
  TransfersSection,
} from "../views/weekly/data";
import { InvestmentWarnings } from "../views/weekly/data/InvestingSection";
import { ageDays, ageWords } from "../views/weekly/data/parts";
import { bigReport } from "./weeklyBig";
import { readyReport } from "./weeklyTopFixture";

const answer = (c: HTMLElement) => c.querySelector(".wd-answer") as HTMLElement;
const closedFolds = (c: HTMLElement) =>
  [...c.querySelectorAll("details.wd-fold")].filter((d) => !(d as HTMLDetailsElement).open);

describe("age in words", () => {
  it("counts calendar days", () => {
    expect(ageDays("2026-12-01", "2026-12-22")).toBe(21);
    expect(ageWords(0)).toBe("today");
    expect(ageWords(1)).toBe("1 day");
    expect(ageWords(19)).toBe("19 days");
    expect(ageWords(21)).toBe("3 weeks");
    expect(ageWords(70)).toBe("2 months");
  });
});

describe("every data section opens with one line of answer and a mark", () => {
  const d = bigReport();
  const cases: [string, JSX.Element, RegExp][] = [
    ["MoneyWiz", <MoneyWizSection key="m" data={d} />, /14 of 14 accounts/],
    ["Cards", <CardsSection key="c" data={d} />, /9 spending categories/],
    ["Forecast", <ForecastSection key="f" data={d} />, /Lowest month end/],
    ["Investing", <InvestingSection key="i" data={d} />, /4 of 4 accounts verified/],
    ["Transfers", <TransfersSection key="t" data={d} />, /7 possible moves/],
    ["Budgets", <BudgetsSection key="b" data={d} />, /6 of 6 count every row/],
    ["Open items", <OpenItemsSection key="o" data={d} />, /to do/],
    ["Checked", <CheckedSection key="k" data={d} />, /12 checks ran/],
  ];
  for (const [name, el, text] of cases) {
    it(name, () => {
      const { container } = render(el);
      const a = answer(container);
      expect(a.textContent).toMatch(text);
      expect(a.querySelector(".wd-mark")?.textContent).toMatch(/Fine|To do|Look at this|Blocked/);
      // the answer comes straight after the heading
      expect(a.previousElementSibling?.tagName).toBe("H3");
    });
  }
});

describe("rows", () => {
  it("folds every row when all are fine, under a line that says so", () => {
    const { container } = render(<MoneyWizSection data={bigReport()} />);
    expect(screen.getByText("Show all 14 accounts, all match")).toBeTruthy();
    expect(closedFolds(container).length).toBe(1);
    expect(screen.queryByRole("table", { name: "MoneyWiz accounts against the bank" })).toBeNull();
  });

  it("shows at most five rows and folds the rest with its count", () => {
    const rows = bigReport().moneywiz.rows ?? [];
    rows[3] = { ...rows[3], off: true, difference: "$9.00" };
    const d = bigReport({ moneywiz: { accounts: 14, toAdd: 0, rows } } as Partial<WeeklyData>);
    render(<MoneyWizSection data={d} />);
    const table = screen.getByRole("table", { name: "MoneyWiz accounts against the bank" });
    expect(within(table).getAllByRole("row").length).toBe(1 + 5);
    expect(screen.getByText("Show 9 more, all match")).toBeTruthy();
  });

  it("puts a row that needs a look first and never folds it", () => {
    const rows = bigReport().moneywiz.rows ?? [];
    rows[12] = { ...rows[12], off: true, difference: "$40.00" };
    const d = bigReport({ moneywiz: { accounts: 14, toAdd: 0, rows } } as Partial<WeeklyData>);
    const { container } = render(<MoneyWizSection data={d} />);
    const first = within(screen.getByRole("table", { name: "MoneyWiz accounts against the bank" })).getAllByRole(
      "row",
    )[1];
    expect(first.textContent).toContain("Account 12");
    expect(first.textContent).toMatch(/Look/);
    expect(answer(container).textContent).toMatch(/13 of 14 accounts/);
    const folded = closedFolds(container)
      .map((f) => f.textContent)
      .join("");
    expect(folded).not.toContain("Account 12");
  });

  it("drops a column that says the same in every row and says it once", () => {
    const d = bigReport();
    d.moneywiz.rows = (d.moneywiz.rows ?? []).map((r) => ({ ...r, lastDay: "2026-12-20" }));
    const { container } = render(<MoneyWizSection data={d} />);
    const heads = screen.getAllByRole("columnheader").map((h) => h.textContent);
    expect(heads).not.toContain("Difference");
    expect(heads).not.toContain("Last export");
    expect(container.querySelector(".wd-same")?.textContent).toMatch(/Difference \$0\.00/);
    expect(container.querySelector(".wd-same")?.textContent).toMatch(/Last export Dec 20/);
  });

  it("right-aligns numbers", () => {
    render(<CardsSection data={bigReport()} />);
    const heads = screen.getAllByRole("columnheader");
    expect(heads.find((h) => h.textContent === "A year")?.className).toContain("num");
  });

  it("says a stale number is old, with its age, and never folds it", () => {
    const rows = bigReport().moneywiz.rows ?? [];
    rows[10] = { ...rows[10], lastDay: "2026-12-03" };
    const d = bigReport({ moneywiz: { accounts: 14, toAdd: 0, rows } } as Partial<WeeklyData>);
    const { container } = render(<MoneyWizSection data={d} />);
    const old = container.querySelector(".wd-old");
    expect(old?.textContent).toMatch(/old, 19 days/);
    expect(old?.closest("details")).toBeNull();
  });
});

describe("budgets", () => {
  it("keeps a broken budget and its fix visible; folds the ones that count", () => {
    const d = bigReport({
      budgets: {
        headers: ["Budget", "Amount", "Check"],
        rows: [
          ["CANARY A", "$10", "counts every row"],
          ["CANARY B", "$20", "no category ticked"],
        ],
        summary: "1 of 2 budgets count every row of their categories.",
        notes: ["CANARY B: no category is ticked."],
      },
    } as Partial<WeeklyData>);
    const { container } = render(<BudgetsSection data={d} />);
    expect(answer(container).textContent).toMatch(/1 of 2 count every row/);
    expect(screen.getByText("no category ticked")).toBeTruthy();
    expect(screen.getByText("CANARY B: no category is ticked.")).toBeTruthy();
    expect(screen.getByRole("table", { name: "Budgets check" })).toBeTruthy();
  });
});

describe("investing", () => {
  it("shows each hold in full before investment decisions", () => {
    const { container } = render(<InvestmentWarnings data={bigReport()} />);
    const holds = container.querySelectorAll(".wd-hold");
    expect(holds.length).toBe(2);
    expect(holds[0].textContent).toContain("Hold A");
    expect(holds[0].textContent).toContain("First sentence of A.");
    expect(holds[0].textContent).toContain("Second sentence of A");
    for (const hold of holds) {
      expect(hold.closest("details")).toBeNull();
      expect(hold.querySelector("details")).toBeNull();
    }
  });

  it("shows the next three dates and folds the later ones", () => {
    const { container } = render(<InvestingSection data={bigReport({ holds: [] })} />);
    const open = [...container.querySelectorAll(".wd-steps > li")].filter((li) => !li.closest("details.wd-fold"));
    expect(open.map((li) => li.querySelector("b")?.textContent)).toEqual(["Step 1", "Step 2", "Step 3"]);
    expect(screen.getByText("Show 3 later dates")).toBeTruthy();
  });

  it("keeps an overdue step visible", () => {
    const d = bigReport({ holds: [] });
    d.calendar[4] = { ...d.calendar[4], by: "2026-12-10" };
    const { container } = render(<InvestingSection data={d} />);
    const open = [...container.querySelectorAll(".wd-steps > li")].filter((li) => !li.closest("details.wd-fold"));
    expect(open[0].textContent).toContain("Step 5");
    expect(open[0].textContent).toMatch(/overdue/i);
  });

  it("marks an unverified account and the answer says so", () => {
    const d = bigReport();
    d.fiveDay.rows[3] = { ...d.fiveDay.rows[3], status: "Not verified", cause: "Balance is 9 days old." };
    const { container } = render(<InvestingSection data={d} />);
    expect(answer(container).textContent).toMatch(/3 of 4 accounts verified/);
    expect(answer(container).querySelector(".wd-mark")?.textContent).toMatch(/Look at this/);
  });
});

describe("other sections", () => {
  it("marks a forecast under the floor", () => {
    const d = bigReport();
    d.forecast.low = { month: "2027-01", end: 3000 };
    const { container } = render(<ForecastSection data={d} />);
    expect(answer(container).textContent).toMatch(/under your floor/);
    expect(answer(container).querySelector(".wd-mark")?.textContent).toMatch(/Look at this/);
  });

  it("names moves waiting for funding even with no ready estimates", () => {
    const d = bigReport({
      transfers: { rows: [], holds: ["Wait for pay · CANARY bank → savings"] },
    } as Partial<WeeklyData>);
    const { container } = render(<TransfersSection data={d} />);
    expect(container.textContent).toContain("Wait for pay · CANARY bank → savings");
    expect(container.textContent).not.toContain("No additional");
  });

  it("shows a blocked transfer plan as blocked", () => {
    const d = bigReport({ transfers: { rows: [], error: "engine failed" } } as Partial<WeeklyData>);
    const { container } = render(<TransfersSection data={d} />);
    expect(answer(container).querySelector(".wd-mark")?.textContent).toMatch(/Blocked/);
  });

  it("keeps every open ask in view and folds fine tasks", () => {
    const { container } = render(<OpenItemsSection data={bigReport()} />);
    expect(screen.getByText("Sign in to the CANARYBANK site")).toBeTruthy();
    expect(screen.getByText("Show 5 more, none due yet")).toBeTruthy();
    expect(container.querySelectorAll("details.wd-fold").length).toBe(1);
  });

  it("folds the checked list under a closed line that states the result", () => {
    const { container } = render(<CheckedSection data={bigReport()} />);
    expect(screen.getByText("12 checks ran: show them")).toBeTruthy();
    expect(closedFolds(container).length).toBe(1);
  });
});

describe("marks and labels", () => {
  it("shows the card no account can pay, with and without moves", () => {
    const caveat =
      'The plan is not complete: Lone card owes $42.00 and no account is set to pay it; 1 move could not be planned. See "Not checked" and "Not planned" below.';
    const said =
      "The plan is not complete: Lone card owes $42.00 and no account is set to pay it; 1 move could not be planned.";
    const none = render(
      <TransfersSection data={bigReport({ transfers: { rows: [], caveat } } as Partial<WeeklyData>)} />,
    );
    expect(answer(none.container).textContent).toContain(said);
    expect(answer(none.container).textContent).not.toContain("below");
    none.unmount();
    const d = bigReport();
    d.transfers.caveat = caveat;
    render(<TransfersSection data={d} />);
    expect(screen.getByText(said)).toBeTruthy();
  });

  it("never calls an incomplete transfer plan fine", () => {
    const caveat = 'The plan is not complete: 1 balance is missing. See "Not checked" below.';
    const none = render(
      <TransfersSection data={bigReport({ transfers: { rows: [], caveat } } as Partial<WeeklyData>)} />,
    );
    expect(answer(none.container).querySelector(".wd-mark")?.textContent).toMatch(/Look at this/);
    expect(answer(none.container).textContent).toContain("The plan is not complete: 1 balance is missing.");
    none.unmount();
    const d = bigReport();
    d.transfers.caveat = caveat;
    render(<TransfersSection data={d} />);
    expect(screen.getByText("The plan is not complete: 1 balance is missing.")).toBeTruthy();
  });

  it("marks unconfirmed moves for review, and no moves as Fine", () => {
    const { container, unmount } = render(<TransfersSection data={bigReport()} />);
    expect(answer(container).querySelector(".wd-mark")?.textContent).toMatch(/Look at this/);
    expect(answer(container).textContent).not.toMatch(/due now|moves to make/);
    unmount();
    const none = render(<TransfersSection data={bigReport({ transfers: { rows: [] } } as Partial<WeeklyData>)} />);
    expect(answer(none.container).querySelector(".wd-mark")?.textContent).toMatch(/Fine/);
  });

  it("shows the kind of a task in words, never its id", () => {
    const { container } = render(<OpenItemsSection data={bigReport()} />);
    const text = container.textContent ?? "";
    expect(text).toContain("Changes a setting");
    expect(text).not.toMatch(/\bsettings\b|\bread\b/);
  });
});

describe("folds", () => {
  it("open for print and close again after", () => {
    const { container } = render(<CheckedSection data={bigReport()} />);
    const d = container.querySelector("details") as HTMLDetailsElement;
    expect(d.open).toBe(false);
    fireEvent(window, new Event("beforeprint"));
    expect(d.open).toBe(true);
    fireEvent(window, new Event("afterprint"));
    expect(d.open).toBe(false);
  });

  it("leave a fold the reader opened open after printing", () => {
    const { container } = render(<CheckedSection data={bigReport()} />);
    const d = container.querySelector("details") as HTMLDetailsElement;
    d.open = true;
    fireEvent(window, new Event("beforeprint"));
    fireEvent(window, new Event("afterprint"));
    expect(d.open).toBe(true);
  });
});

describe("the page", () => {
  afterEach(() => vi.useRealTimers());
  it("renders a report of real size with each transfer plan once", async () => {
    const { Weekly } = await import("../views/Weekly");
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-12-22T12:00:00"));
    render(<Weekly user="alex" api={{ load: async () => readyReport(bigReport()) }} />);
    await screen.findByRole("heading", { name: "Transfer plan" });
    expect(document.querySelectorAll('[aria-label="Transfer plan"]').length).toBe(1);
    expect(document.querySelectorAll(".wd-answer").length).toBeGreaterThanOrEqual(8);
  });
});
