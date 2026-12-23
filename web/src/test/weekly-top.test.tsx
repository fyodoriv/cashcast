import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Weekly } from "../views/Weekly";
import { withoutActions } from "../views/weekly/top/ActionsList";
import { allText, bySize, gapSize, itemText } from "../views/weekly/top/ItemCards";
import { downloadLines, relDay, splitCause, whoCounts } from "../views/weekly/top/groups";
import { bigChecks, check, weeklyData } from "./weeklyTopFixture";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

async function open(data = weeklyData(bigChecks())) {
  render(<Weekly user="alex" api={{ load: async () => data }} />);
  await screen.findByText(/^Weekly sync:/);
}

describe("weekly top: pure helpers", () => {
  it("counts who must act, a blocked check always the person's", () => {
    const c = [
      check("a", "Data", "open", { next: { text: "x", who: "agent" } }),
      check("b", "Data", "blocked", { next: { text: "x", who: "agent" } }),
      check("c", "Data", "open"),
    ];
    expect(whoCounts(c)).toEqual({ you: 2, agent: 1 });
  });

  it("says a day in words for a week, then as a date", () => {
    expect(relDay("2026-01-04", "2026-01-04")).toBe("today");
    expect(relDay("2026-01-03", "2026-01-04")).toBe("yesterday");
    expect(relDay("2026-01-01", "2026-01-04")).toBe("3 days ago");
    expect(relDay("2025-12-01", "2026-01-04")).toBe("Dec 1");
    expect(relDay(null, "2026-01-04")).toBe("no date");
  });

  it("splits a long cause into its first clause and one entry per part", () => {
    expect(splitCause("5 pairs, total gap $1.00; A: 1; B: 2")).toEqual({
      lead: "5 pairs, total gap $1.00",
      rest: ["A: 1", "B: 2"],
    });
    expect(splitCause("one clause, with commas")).toEqual({ lead: "one clause, with commas", rest: [] });
    expect(splitCause("")).toEqual({ lead: "", rest: [] });
  });

  it("makes one line per bank, file before balance", () => {
    const lines = downloadLines(
      [
        check("balance-x", "Downloads", "pass", { label: "Alpha: live balance", measuredOn: "2026-01-03" }),
        check("download-x", "Downloads", "pass", { label: "Alpha: newest row", measuredOn: "2026-01-04" }),
      ],
      "2026-01-04",
    );
    expect(lines).toEqual([{ key: "x", text: "Alpha: file today, balance yesterday" }]);
  });

  it("sorts the largest gap first from numbers and from money text", () => {
    expect(gapSize("$1,200.50")).toBe(1200.5);
    expect(gapSize(-3)).toBe(3);
    expect(gapSize("none")).toBe(0);
    const mk = (title: string, gap: string | number) => ({
      title,
      accounts: [],
      months: [],
      rows: 1,
      gap,
      reasons: [],
    });
    expect(bySize([mk("small", "$5"), mk("big", 900), mk("mid", "$40")]).map((i) => i.title)).toEqual([
      "big",
      "mid",
      "small",
    ]);
  });
});

describe("weekly top: the status block", () => {
  it("opens with a glance header: result, N of M, who acts, when it was read", async () => {
    await open();
    const glance = document.querySelector(".wt-glance") as HTMLElement;
    expect(within(glance).getByText(/^Weekly sync:/).textContent).toBe(
      "Weekly sync: not finished, 30 of 32 checks pass",
    );
    const text = glance.textContent ?? "";
    expect(text).toContain("30 of 32 checks pass");
    expect(text).toContain("1 needs you");
    expect(text).toContain("1 needs the agent");
    expect(text).toContain("Read Jan 4");
  });

  it("says N of M once: in the banner, not again in a chip", async () => {
    await open();
    const chips = [...document.querySelectorAll(".wt-facts li")].map((l) => l.textContent);
    expect(chips.some((c) => /checks pass/.test(c ?? ""))).toBe(false);
    expect(screen.getAllByText(/30 of 32/)).toHaveLength(1);
  });

  it("titles a card with the check's label, never its id", async () => {
    await open();
    const titles = [...document.querySelectorAll(".wt-card-title")].map((h) => h.textContent);
    expect(titles).toEqual(["Rows needing a category decision", "Statistics check items needing a decision"]);
  });

  it("says nothing needs anyone when every check passes", async () => {
    await open(weeklyData([check("a", "Data", "pass")]));
    expect(document.querySelector(".wt-glance")?.textContent).toContain("Nothing needs you or the agent");
    expect(document.querySelector(".wt-cards")).toBeNull();
  });

  it("shows every open check as a card, never inside a closed fold", async () => {
    await open();
    const cards = within(screen.getByRole("list", { name: "Checks not finished" })).getAllByRole("listitem", {});
    expect(cards.filter((c) => c.classList.contains("wt-card"))).toHaveLength(2);
    for (const c of document.querySelectorAll(".wt-card")) expect(c.closest("details")).toBeNull();
  });

  it("gives a card its count, who acts, the next step, one button, and the cause as short lines", async () => {
    await open();
    const card = document.getElementById("check-data-check-items") as HTMLElement;
    expect(card.textContent).toContain("Now 5");
    expect(card.textContent).toContain("goal 0");
    expect(within(card).getByText("5 pairs, total gap $120.00")).toBeTruthy();
    const lines = within(card)
      .getAllByRole("listitem")
      .map((l) => l.textContent);
    expect(lines).toEqual(["Pair A: 2 rows", "Pair B: 3 rows"]);
    expect(within(card).getByText("Agent")).toBeTruthy();
    const mine = document.getElementById("check-category-decisions") as HTMLElement;
    expect(within(mine).getByText("You")).toBeTruthy();
    expect(within(mine).getByRole("link", { name: "Open" }).getAttribute("href")).toBe("/#/fixcategories");
    expect(within(card).queryByRole("link")).toBeNull();
  });

  it("makes one closed line per group that states its result", async () => {
    await open();
    const groups = within(screen.getByRole("list", { name: "Checks by group" })).getAllByRole("listitem", {});
    const lines = groups.filter((g) => g.classList.contains("wt-group"));
    expect(lines.map((g) => g.querySelector("b")?.textContent)).toEqual([
      "Downloads",
      "MoneyWiz",
      "Investments",
      "Forecast",
      "Data",
      "Tasks",
      "Access",
    ]);
    expect(lines[0].textContent).toContain("12 of 12 pass");
    expect(lines[0].textContent).toContain("oldest read Jan 3");
    expect(lines[2].textContent).toContain("4 of 4 pass");
    for (const d of document.querySelectorAll("details.wt-fold")) expect((d as HTMLDetailsElement).open).toBe(false);
  });

  it("says a group with an open check has one, and links to that check above", async () => {
    await open();
    const mw = screen.getByText("5 of 6 pass, 1 open").closest("li") as HTMLElement;
    const link = within(mw).getByRole("link");
    expect(link.getAttribute("href")).toBe("#check-category-decisions");
    expect(link.textContent).toContain("1 open check");
    expect(document.getElementById("check-category-decisions")).toBeTruthy();
    const scroll = vi.fn();
    (document.getElementById("check-category-decisions") as HTMLElement).scrollIntoView = scroll;
    fireEvent.click(link);
    expect(scroll).toHaveBeenCalled();
  });

  it("gives every group the same four cells: mark, name, count, then the date or a slot for the link", async () => {
    await open();
    const rows = [...document.querySelectorAll(".wt-group")];
    expect(rows).toHaveLength(7);
    for (const row of rows) {
      const cells = [...(row.querySelector("summary") as HTMLElement).children].map((c) => c.className || c.tagName);
      expect(cells).toHaveLength(4);
      expect(cells.slice(0, 3)).toEqual(["wt-g-mark", "B", "wt-g-result"]);
      expect(cells[3]).toBe(row.classList.contains("wt-group-open") ? "wt-g-slot" : "muted wt-g-date");
      expect(row.querySelector(".wt-g-link") !== null).toBe(row.classList.contains("wt-group-open"));
    }
  });

  it("lists one line per bank inside Downloads, not two rows", async () => {
    await open();
    const dl = screen.getByText("12 of 12 pass").closest("details") as HTMLElement;
    const rows = within(dl).getAllByRole("listitem", { hidden: true });
    expect(rows).toHaveLength(6);
    expect(rows[0].textContent).toBe("Alpha Bank: file today, balance yesterday");
    expect(rows[1].textContent).toBe("Beta Credit: file today, balance today");
  });

  it("opens every fold to print and puts them back after", async () => {
    await open();
    const folds = [...document.querySelectorAll<HTMLDetailsElement>("details.wt-fold")];
    expect(folds.length).toBeGreaterThan(3);
    act(() => {
      window.dispatchEvent(new Event("beforeprint"));
    });
    expect(folds.every((d) => d.open)).toBe(true);
    act(() => {
      window.dispatchEvent(new Event("afterprint"));
    });
    expect(folds.every((d) => !d.open)).toBe(true);
  });
});

const RICH = [
  {
    title: "Money moved between two of your accounts, but the two sides do not match",
    accounts: ["Test Chequing", "Test Card"],
    months: ["Nov 2026", "Dec 2026"],
    rows: 4,
    gap: "$40.00",
    reasons: ["one side is missing", "dates are 6 days apart"],
    question: "Which side is right?",
    href: "/#/fixcategories?pair=1",
  },
  {
    title: "A second pair",
    accounts: ["Test Savings", "Test Chequing"],
    months: ["Dec 2026"],
    rows: 2,
    gap: "$900.00",
    reasons: ["amounts differ"],
    question: "Which side is right?",
    href: "/#/fixcategories?pair=2",
  },
];

function richData() {
  return weeklyData([check("data-check-items", "Data", "open", { items: RICH as never })]);
}

describe("weekly top: item cards", () => {
  it("draws one card per item, largest gap first, with reasons as bullets and a button to decide it", async () => {
    await open(richData());
    const items = document.querySelectorAll<HTMLElement>(".wt-item");
    expect(items).toHaveLength(2);
    expect(items[0].querySelector("h5")?.textContent).toBe("A second pair");
    const first = items[1];
    expect(first.textContent).toContain("Test Chequing and Test Card");
    expect(first.textContent).toContain("Nov 2026, Dec 2026");
    expect(
      within(first)
        .getAllByRole("listitem")
        .map((l) => l.textContent),
    ).toEqual(["one side is missing", "dates are 6 days apart"]);
    const decide = within(first).getByRole("link", { name: /Decide this one/ });
    expect(decide.getAttribute("href")).toBe("/#/fixcategories?pair=1");
  });

  it("builds clean plain text with line breaks for one item and for all", () => {
    expect(itemText(RICH[0])).toBe(
      [
        "Money moved between two of your accounts, but the two sides do not match",
        "Accounts: Test Chequing, Test Card",
        "Months: Nov 2026, Dec 2026",
        "Rows: 4",
        "Gap: $40.00",
        "Reasons:",
        "- one side is missing",
        "- dates are 6 days apart",
        "Question: Which side is right?",
      ].join("\n"),
    );
    const all = allText("Check", RICH);
    expect(all.startsWith("Check: 2 items\n\nA second pair\n")).toBe(true);
  });

  it("copies, shows Copied for 2 seconds in a live region, then clears it", async () => {
    const write = vi.fn().mockResolvedValue(undefined);
    Object.assign(navigator, { clipboard: { writeText: write } });
    await open(richData());
    vi.useFakeTimers();
    const copy = screen.getAllByRole("button", { name: /^Copy /, hidden: false })[0];
    const note = copy.parentElement?.querySelector("output") as HTMLElement;
    expect(note.tagName).toBe("OUTPUT");
    await act(async () => {
      fireEvent.click(copy);
    });
    expect(write).toHaveBeenCalledTimes(1);
    expect(write.mock.calls[0][0]).toContain("Gap:");
    expect(note.textContent).toBe("Copied");
    act(() => {
      vi.advanceTimersByTime(2100);
    });
    expect(note.textContent).toBe("");
    vi.useRealTimers();
  });

  it("says so when copying fails", async () => {
    Object.assign(navigator, { clipboard: { writeText: vi.fn().mockRejectedValue(new Error("denied")) } });
    await open(richData());
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /^Copy all/ }));
    });
    expect(screen.getByText(/Copy failed/)).toBeTruthy();
  });

  it("falls back to today's text when the items have the old shape", async () => {
    const data = weeklyData([
      check("data-check-items", "Data", "open", {
        items: [{ name: "Old item", count: 2, next: { text: "Look.", who: "you" } }],
      }),
    ]);
    await open(data);
    expect(document.querySelector(".wt-item")).toBeNull();
    expect(screen.getByText(/Old item: 2\. Look\. \(you\)/)).toBeTruthy();
  });
});

describe("weekly top: Today and This week", () => {
  const rows = [
    { when: "Today", action: "Move money", why: "Rent is due", planB: "Use the card" },
    { when: "Friday", action: "Pay the card", why: "", planB: "" },
  ];

  it("shows when and the action in bold, with Why and Plan B folded", async () => {
    await open(weeklyData([check("a", "Data", "pass")], { actions: { asOf: "2026-01-04", stale: false, rows } }));
    const today = document.getElementById("report-today") as HTMLElement;
    const li = within(today).getByText("Move money").closest("li") as HTMLElement;
    expect(within(li).getByText("Today")).toBeTruthy();
    expect(within(li).getByText("Move money").tagName).toBe("B");
    const fold = li.querySelector("details") as HTMLDetailsElement;
    expect(fold.open).toBe(false);
    expect(fold.textContent).toContain("Rent is due");
    expect(fold.textContent).toContain("Use the card");
    const rest = document.getElementById("report-rest") as HTMLElement;
    const friday = within(rest).getByText("Pay the card").closest("li") as HTMLElement;
    expect(friday.querySelector("details")).toBeNull();
  });

  it("shows an action once: a note line that repeats an action is dropped", async () => {
    const data = weeklyData([check("a", "Data", "pass")], {
      notes: {
        today: ["Move money.", "Check the rent site.", "move money"],
        restOfWeek: [],
        changed: [],
        improvements: [],
        checked: [],
        asks: [],
      },
      actions: { asOf: "2026-01-04", stale: false, rows },
    });
    await open(data);
    const today = document.getElementById("report-today") as HTMLElement;
    expect(within(today).getAllByText(/^move money\.?$/i)).toHaveLength(1);
    expect(within(today).getByText("Check the rent site.")).toBeTruthy();
  });

  it("matches a note to an action by its words, not its punctuation or case", () => {
    const block = {
      asOf: "",
      stale: false,
      rows: [{ when: "Today", action: "Pay the card in full", why: "", planB: "" }],
    };
    expect(withoutActions(["pay the card, in full.", "Something else"], block)).toEqual(["Something else"]);
    expect(withoutActions(["Pay the card in full from Chequing today"], block)).toEqual([]);
    expect(withoutActions(["Pay"], block)).toEqual(["Pay"]);
  });

  it("keeps the stale warning visible, never folded", async () => {
    await open(weeklyData([check("a", "Data", "pass")], { actions: { asOf: "2025-12-28", stale: true, rows } }));
    const note = screen.getByText(/not today/);
    expect(note.closest("details")).toBeNull();
  });

  it("folds only the entries past six in Changes, and counts them", async () => {
    const changed = Array.from({ length: 8 }, (_, i) => `Change ${i + 1}`);
    await open(
      weeklyData([check("a", "Data", "pass")], {
        notes: { today: [], restOfWeek: [], changed, improvements: ["One"], checked: [], asks: [] },
      }),
    );
    const block = document.getElementById("report-changed") as HTMLElement;
    expect(within(block).getByText("2 more").closest("details")?.open).toBe(false);
    expect(within(block).getByText("Change 6").closest("details")).toBeNull();
    expect(document.getElementById("report-improvements")?.querySelector("details")).toBeNull();
  });
});
