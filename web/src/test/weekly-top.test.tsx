import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { StatusBlock, Weekly } from "../views/Weekly";
import { usePrintOpen } from "../views/reportParts";
import { withoutActions } from "../views/weekly/top/ActionsList";
import { allText, bySize, gapSize, isRich, itemText } from "../views/weekly/top/ItemCards";
import { downloadLines, relDay, splitCause, whoCounts } from "../views/weekly/top/groups";
import { bigChecks, check, readyReport, weeklyData } from "./weeklyTopFixture";

it.each(["Check", "Hold"] as const)("withholds every instruction until a %s is resolved", async (status) => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-01-04T12:00:00"));
  const d = weeklyData([check("card-sign", "Downloads", "pass")]);
  const base = { asOf: d.today, next: "CANARY private instructions", evidence: "CANARY evidence" };
  d.actions.payments = [
    { ...base, status: "Pay", subject: "CANARY pay" },
    { ...base, status, subject: "CANARY pending" },
  ];
  d.notes.today = ["CANARY money move"];
  d.actions.rows = [{ when: "Today", action: "CANARY move", why: "", planB: "" }];
  const { container } = render(<Weekly user="alex" api={{ load: async () => d }} />);
  await screen.findByRole("button", { name: "Questions" });
  expect(container.textContent).not.toMatch(/CANARY|Pay or transfer now|Do now|Today/);
  expect(container.querySelectorAll(".report-block, .report-nav, .review-links")).toHaveLength(0);
  expect(screen.queryByRole("region", { name: "Your answers" })).toBeNull();
  expect(screen.getByText("Questions").closest("li")?.dataset.state).toBe("done");
  expect(screen.getByText("Payment checks").closest("li")?.dataset.state).toBe("blocked");
  fireEvent.click(screen.getByRole("button", { name: "Payment checks" }));
  expect(screen.getByRole("region", { name: "Review details" }).textContent).toContain("CANARY pending");
  expect(container.querySelector("input, select, textarea")).toBeNull();
  expect(container.textContent).not.toContain("CANARY private instructions");
});

it("keeps automatic bank and sync holds out of Questions and shows their evidence from Account checks", async () => {
  const data = weeklyData([check("card-sign", "Downloads", "open"), check("reminders-sync", "Tasks", "open")]);
  await openReport(data);
  expect(screen.getByText("Questions").closest("li")?.dataset.state).toBe("done");
  expect(screen.getByText("Account checks").closest("li")?.dataset.state).toBe("blocked");
  expect(screen.queryByText("Needs input")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Questions" }));
  expect(screen.getByText("No transaction decisions left.")).toBeTruthy();
  for (const name of ["Card evidence", "Sync status"]) {
    fireEvent.click(screen.getByRole("button", { name: "Account checks" }));
    fireEvent.click(screen.getByRole("button", { name }));
    const panel = screen.getByRole("region", { name: "Review details" });
    expect(document.activeElement).toBe(panel);
    expect(panel.querySelector("input, select, textarea")).toBeNull();
    expect(panel.textContent).not.toMatch(/Choose whether|Check the remaining|Your answers/);
  }
});

it("asks only about open category and transfer pair decisions", async () => {
  const data = weeklyData([
    check("category-decisions", "MoneyWiz", "open", { value: "1" }),
    check("data-check-items", "Data", "open", { items: [{ ...RICH[0], kind: "transfer-pair" }] }),
    check("reminders-sync", "Tasks", "open"),
  ]);
  await openReport(data);
  fireEvent.click(screen.getByRole("button", { name: "Needs input for Questions" }));
  const panel = screen.getByRole("region", { name: "Review details" });
  expect(within(panel).getByRole("link", { name: "Fix categories" }).getAttribute("href")).toBe("#/fixcategories");
  expect(within(panel).getByRole("link", { name: "Review transfers" }).getAttribute("href")).toBe(
    "#/fixcategories?group=transfers-to-check",
  );
  expect(panel.querySelector("input, select, textarea")).toBeNull();
});

it("keeps unread transaction checks on hold without asking for a category", async () => {
  await openReport(weeklyData([check("category-decisions", "Data", "unknown", { link: "/#/fixcategories" })]));
  expect(screen.getByText("Questions").closest("li")?.dataset.state).toBe("blocked");
  fireEvent.click(screen.getByRole("button", { name: "Questions" }));
  expect(screen.getByText("Transaction checks unavailable.")).toBeTruthy();
  expect(screen.queryByRole("link", { name: "Fix categories" })).toBeNull();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

function TestStatus({ data }: { data: ReturnType<typeof weeklyData> }) {
  usePrintOpen();
  return (
    <div className="report">
      {data.status && <StatusBlock status={data.status} today={data.today} readOn={data.numbersAsOf} />}
    </div>
  );
}
async function open(data = weeklyData(bigChecks())) {
  render(<TestStatus data={data} />);
  await screen.findByText(/^Weekly sync:/);
}
async function openReport(data = readyReport()) {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-01-04T12:00:00"));
  render(<Weekly user="alex" api={{ load: async () => data }} />);
  await screen.findByRole("button", { name: "Questions" });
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
    const mk = (title: string, gap: string | number | null) => ({
      kind: "check",
      title,
      months: [],
      rows: 1,
      gap,
      reasons: [],
      ask: "",
      link: null,
    });
    expect(bySize([mk("small", "$5"), mk("none", null), mk("big", 900), mk("mid", "$40")]).map((i) => i.title)).toEqual(
      ["big", "mid", "small", "none"],
    );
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

// Shapes copied from the statistics lane's test (engine/tests/web_reports.rs), with synthetic names.
const RICH = [
  {
    id: "p1",
    kind: "transfer-pair",
    title: "Bank A / Card B",
    name: "Bank A / Card B",
    count: 2,
    rows: 2,
    months: ["2026-03"],
    gap: "50.00",
    reasons: ["The other half is a plain row in Bank X (counted as income).", "Two possible partners."],
    ask: "Which row is the other half?",
    link: "/#/fixcategories?group=transfers-to-check&pair=Bank%20A%20%2F%20Card%20B",
    next: { text: "Decide it.", who: "you" },
  },
  {
    id: "p2",
    kind: "transfer-pair",
    title: "Bank A / Cash",
    name: "Bank A / Cash",
    count: 1,
    rows: 1,
    months: ["2026-04"],
    gap: "900.00",
    reasons: ["No other half in any account."],
    ask: "Was this a cash withdrawal?",
    link: "/#/fixcategories?group=transfers-to-check&pair=Bank%20A%20%2F%20Cash",
    next: { text: "Decide it.", who: "you" },
  },
  {
    id: "d1",
    kind: "duplicate-group",
    title: "Possible duplicate rows",
    name: "Possible duplicate rows",
    count: 1,
    rows: 3,
    months: ["2026-04"],
    gap: null,
    reasons: ["Same date and amount."],
    ask: "Are these the same row?",
    link: null,
    accounts: ["Bank C"],
    next: { text: "Look.", who: "you" },
  },
];

function richData() {
  return weeklyData([check("data-check-items", "Data", "open", { items: RICH as never })]);
}

describe("weekly top: item cards", () => {
  it("recognises the statistics lane's item shape and not the old one", () => {
    expect(RICH.every(isRich)).toBe(true);
    expect(isRich({ name: "Old", count: 2, next: { text: "x", who: "you" } })).toBe(false);
    expect(isRich(null)).toBe(false);
  });

  it("draws one card per item, largest gap first, with reasons as bullets and a button to decide it", async () => {
    await open(richData());
    const items = document.querySelectorAll<HTMLElement>(".wt-item");
    expect(items).toHaveLength(3);
    expect([...items].map((i) => i.querySelector("h5")?.textContent)).toEqual([
      "Bank A / Cash",
      "Bank A / Card B",
      "Possible duplicate rows",
    ]);
    const pair = items[1];
    expect(pair.textContent).toContain("Mar 2026");
    expect(pair.textContent).toContain("$50.00");
    expect(pair.textContent).toContain("Which row is the other half?");
    expect(
      within(pair)
        .getAllByRole("listitem")
        .map((l) => l.textContent),
    ).toEqual(RICH[0].reasons);
    expect(
      within(pair)
        .getByRole("link", { name: /Decide this one/ })
        .getAttribute("href"),
    ).toBe(RICH[0].link);
    const dupes = items[2];
    expect(dupes.textContent).toContain("Bank C");
    expect(dupes.textContent).not.toContain("Gap");
    expect(within(dupes).queryByRole("link")).toBeNull();
  });

  it("builds clean plain text with line breaks for one item and for all", () => {
    expect(itemText(RICH[0])).toBe(
      [
        "Bank A / Card B",
        "Months: Mar 2026",
        "Rows: 2",
        "Gap: $50.00",
        "Reasons:",
        "- The other half is a plain row in Bank X (counted as income).",
        "- Two possible partners.",
        "Question: Which row is the other half?",
      ].join("\n"),
    );
    const all = allText("Check", RICH);
    expect(all.startsWith("Check: 3 items\n\nBank A / Cash\n")).toBe(true);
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
        items: [{ name: "Old item", count: 2, next: { text: "Look.", who: "you" } }] as never,
      }),
    ]);
    await open(data);
    expect(document.querySelector(".wt-item")).toBeNull();
    expect(screen.getByText(/Old item: 2\. Look\. \(you\)/)).toBeTruthy();
  });
});

describe("weekly top: Today and This week", () => {
  const fiveDay = {
    allVerified: true,
    rows: [
      {
        account: "CANARY",
        holdings: "2026-01-04",
        balance: "2026-01-04",
        orders: "none",
        status: "Verified",
        cause: "",
      },
    ],
  };
  const rows = [
    { when: "Today", action: "Move money", why: "Rent is due", planB: "Use the card" },
    { when: "Friday", action: "Pay the card", why: "", planB: "" },
  ];

  it("shows when and the action in bold, with Why and Plan B in view", async () => {
    await openReport(
      readyReport(
        weeklyData([check("a", "Data", "pass")], { fiveDay, actions: { asOf: "2026-01-04", stale: false, rows } }),
      ),
    );
    const today = document.getElementById("report-today") as HTMLElement;
    const li = within(today).getByText("Move money").closest("li") as HTMLElement;
    expect(within(li).getByText("Today")).toBeTruthy();
    expect(within(li).getByText("Move money").tagName).toBe("B");
    expect(within(li).getByText("Rent is due").closest("details")).toBeNull();
    expect(within(li).getByText("Use the card").closest("details")).toBeNull();
    const rest = document.getElementById("report-rest") as HTMLElement;
    const friday = within(rest).getByText("Pay the card").closest("li") as HTMLElement;
    expect(friday.querySelector("details")).toBeNull();
  });

  it("shows an action once: a note line that repeats an action is dropped", async () => {
    const data = weeklyData([check("a", "Data", "pass")], {
      fiveDay,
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
    await openReport(readyReport(data));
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
    // A line with more words stays: "Do not ..." means the opposite of the action.
    const more = "Do not pay the card in full: it has a credit";
    expect(withoutActions([more, "Pay the card in full from Chequing today"], block)).toEqual([
      more,
      "Pay the card in full from Chequing today",
    ]);
    expect(withoutActions(["Pay"], block)).toEqual(["Pay"]);
  });

  it("does not mount stale actions even in collapsed or printable content", async () => {
    const data = readyReport();
    data.actions = { ...data.actions, asOf: "2025-12-28", stale: true, rows };
    await openReport(data);
    fireEvent(window, new Event("beforeprint"));
    expect(document.body.textContent).not.toMatch(/Move money|Pay the card/);
    expect(document.querySelector(".report-block")).toBeNull();
  });

  it("folds only the entries past six in Changes, and counts them", async () => {
    const changed = Array.from({ length: 8 }, (_, i) => `Change ${i + 1}`);
    await openReport(
      readyReport(
        weeklyData([check("a", "Data", "pass")], {
          notes: { today: [], restOfWeek: [], changed, improvements: ["One"], checked: [], asks: [] },
        }),
      ),
    );
    const block = document.getElementById("report-changed") as HTMLElement;
    expect(within(block).getByText("2 more").closest("details")?.open).toBe(false);
    expect(within(block).getByText("Change 6").closest("details")).toBeNull();
    expect(document.getElementById("report-improvements")?.querySelector("details")).toBeNull();
  });
});

it("keeps the payment list, dated and never as today’s, when the tab returns a day later", async () => {
  const d = readyReport();
  d.actions.payments = [
    { status: "Covered", subject: "CANARY scheduled", asOf: d.today, next: "Check the debit", evidence: "Checked" },
    {
      status: "Pay",
      subject: "CANARY bill",
      asOf: d.today,
      next: "CANARY manual step due 2026-01-05",
      evidence: "Checked",
    },
  ];
  await openReport(d);
  const panel = screen.getByRole("region", { name: "Payments" });
  expect(panel.textContent).toMatch(/Do now.*CANARY manual step due Jan 5.*No manual step.*CANARY scheduled/);
  vi.setSystemTime(new Date("2026-01-05T09:00:00"));
  fireEvent.focus(window);
  await screen.findByText("Review date has passed.");
  expect(document.body.textContent).not.toMatch(/Do now/);
  expect(screen.getByRole("region", { name: "Payments" }).textContent).toMatch(
    /As read on .*Jan 4.*Check again first.*Listed at .*CANARY manual step/,
  );
  expect(screen.queryByRole("heading", { name: "Today" })).toBeNull();
  expect(document.querySelector(".stale-note")?.textContent).toMatch(/Do not pay, transfer or invest/);
});

it.each([
  "old balance",
  "old decision",
  "missing checks",
  "incomplete plan",
  "open card",
  "funding hold",
  "empty decision",
])("keeps instructions hidden with %s", async (reason) => {
  const d = readyReport();
  d.actions.payments = [
    {
      status: "Pay",
      subject: "CANARY bill",
      asOf: reason === "old decision" ? "2026-01-03" : d.today,
      next: "CANARY unsafe",
      evidence: "Checked",
    },
  ];
  if (reason === "old balance") d.numbersAsOf = "2026-01-03";
  if (reason === "missing checks") d.status = null;
  if (reason === "empty decision") d.actions.payments = [];
  if (reason === "incomplete plan") d.transfers.caveat = "CANARY incomplete";
  if (reason === "funding hold") d.transfers.holds = ["Wait for pay · CANARY"];
  if (reason === "open card") d.status = weeklyData([check("card-sign", "Downloads", "open")]).status;
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-01-04T12:00:00"));
  render(<Weekly user="alex" api={{ load: async () => d }} />);
  await screen.findByText(/checks passed ·|Account checks unavailable|Review date has passed/);
  expect(screen.getByText("Payment checks").closest("li")?.textContent).toContain("On hold");
  expect(document.body.textContent).not.toMatch(/CANARY|Do now/);
  expect(document.querySelector(".report-block")).toBeNull();
});

it("shows statement deadlines separately from optional closing targets during a hold", async () => {
  const d = weeklyData([
    check("card-sign", "Downloads", "open"),
    check("data-check-items", "Data", "open", { items: [{ ...RICH[0], kind: "transfer-pair" }] }),
  ]);
  d.actions.payments = [
    { status: "Pay", subject: "CANARY blocked payment", next: "CANARY unsafe", asOf: d.today, evidence: "" },
  ];
  d.cardReviews = [
    {
      name: "CANARY second",
      targetCents: 8000,
      reviewOn: "2026-01-10",
      closesOn: "2026-01-12",
      statement: { remainingCents: 3521, due: null, autopay: "on", asOf: d.today },
    },
    {
      name: "CANARY first",
      targetCents: 1200,
      reviewOn: "2026-01-09",
      closesOn: "2026-01-11",
      statement: { remainingCents: 9204, due: "2026-01-07", autopay: "unknown", asOf: d.today },
    },
  ];
  await openReport(d);
  const box = screen.getByRole("region", { name: "Today" });
  expect(box.textContent).toContain("Payment instructions are on hold");
  expect(box.textContent).toMatch(
    /Statement remaining.*Optional target.*CANARY first.*\$92.04.*Jan.? 7.*\$12.*Jan.? 9.*CANARY second.*\$35.21.*Date unconfirmed.*Autopay on/,
  );
  expect(box.textContent).not.toMatch(/CANARY blocked|CANARY unsafe|nothing due/i);
  expect(within(box).getByRole("link", { name: "Review transfers" }).getAttribute("href")).toBe(
    "#/fixcategories?group=transfers-to-check",
  );
  fireEvent.click(within(box).getByRole("button", { name: "View payment checks" }));
  expect(screen.getByRole("region", { name: "Automatic checks" })).toBeTruthy();
});

it("does not display a stale bill as today's statement", async () => {
  const d = weeklyData([check("card-sign", "Downloads", "open")]);
  d.cardReviews = [
    {
      name: "CANARY card",
      targetCents: null,
      reviewOn: null,
      closesOn: null,
      statement: { remainingCents: 9734, due: "2026-01-08", autopay: "on", asOf: "2026-01-03" },
    },
  ];
  await openReport(d);
  const box = screen.getByRole("region", { name: "Today" });
  expect(box.textContent).toContain("Statement unverified");
  expect(box.textContent).not.toMatch(/97.34|Jan.? 8|Autopay on|nothing due/i);
});

it("shows per-card top-ups after scheduled payments and separates the optional extra", async () => {
  const d = readyReport();
  d.actions.payments = [
    { status: "Pay", subject: "CANARY card", next: "Verified bill", evidence: "Bank", asOf: d.today },
  ];
  d.cardReviews = [
    {
      name: "CANARY card",
      targetCents: 1200,
      reviewOn: "2026-01-09",
      closesOn: "2026-01-11",
      statement: { remainingCents: 9204, due: "2026-01-07", autopay: "off", asOf: d.today },
      postedCents: 17918,
      postedAsOf: d.today,
      scheduledCents: 2000,
      manualCents: 7204,
      extraCents: 7514,
      missing: [],
    },
  ];
  await openReport(d);
  const box = screen.getByRole("region", { name: "Card payments" });
  expect(box.textContent).toMatch(/CANARY card.*179.18.*92.04.*Scheduled.*\$20.*Manual.*72.04.*75.14/i);
  expect(box.textContent).not.toMatch(/on hold|unverified/);
});
