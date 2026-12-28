import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { Shell, VIEWS } from "../App";
import { ticks } from "../Chart";
import { EXAM, OFFICE_CHECKED, QUESTIONS, TOPICS, type Topic, changes } from "../citizenship/questions";
import { friendlyDates, money } from "../format";
import { Markdown } from "../markdown";
import type { Plan, UserSummary } from "../types";
import type { Action } from "../types";
import type { ActionResult, BankSync as BankSyncData, Groceries as GroceriesData, MoneyWizCategories } from "../types";
import type { CheckState, StrategyReport, SyncCheck, Weekly as WeeklyData } from "../types";
import { Actions, type ActionsApi } from "../views/Actions";
import { BankSync, type BankSyncApi, accountState } from "../views/BankSync";
import { Categories, type CategoriesApi, buildOps } from "../views/Categories";
import { CitizenshipTest, examQuestions, makeItem, passed, topicQuestions } from "../views/CitizenshipTest";
import { type DocsApi, Documents } from "../views/Documents";
import { Groceries, type GroceriesApi, belowPriciest, parseItems } from "../views/Groceries";
import { applyWhatIf } from "../views/PlanAhead";
import { Strategy } from "../views/Strategy";
import { Weekly, clock } from "../views/Weekly";

// jsdom has no ResizeObserver; Recharts' ResponsiveContainer needs one.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;
import fixture from "./fixture.json";

const plan = fixture.plan as unknown as Plan;
const users = fixture.users as UserSummary[];

afterEach(cleanup);

// What each view must show from the synthetic person (see scripts/web-fixture.sh).
const EXPECT: Record<string, RegExp> = {
  plan: /Cash limit today[\s\S]*Forecast to invest by/,
  overview: /Net total[\s\S]*Highest ranked option[\s\S]*Net cash back a year/,
  net: /Net total[\s\S]*Options, best first/,
  forecast: /Month end/,
  review: /Next review/,
  cashback: /Test Grocery 4%/,
  credit: /Target at close/,
  reserve: /Emergency fund/,
  tax: /marginal/,
  relocation: /Compare what you could save after a move/,
  payments: /avoidable fee/,
  budget: /Budget proposals/,
  alternatives: /Test Costly/,
  holdings: /XEQT[\s\S]*Checks[\s\S]*E\*TRADE reports 40 sellable/,
  services: /Kraken/,
  knowledge: /sourced facts/,
  privacy: /agent:aggregates/,
  documents: /Documents/,
  categories: /Categories/,
  fixcategories: /Fix categories/,
  weekly: /Weekly report/,
  strategy: /Strategy report/,
  banksync: /Bank sync/,
  groceries: /Groceries/,
  citizenship: /Citizenship test[\s\S]*112 questions[\s\S]*Mock test/,
  actions: /bin\/cashcast actions/,
};

describe("every view renders the synthetic plan", () => {
  it("has 26 views, each with an expectation", () => {
    expect(VIEWS).toHaveLength(26);
    expect(Object.keys(EXPECT).sort()).toEqual(VIEWS.map((v) => v.id).sort());
  });

  for (const view of VIEWS) {
    it(`renders ${view.label}`, async () => {
      await act(async () => {
        render(<Shell plan={plan} users={users} user="alex" setUser={() => {}} initialView={view.id} />);
      });
      const main = screen.getByRole("main");
      expect(main.textContent).toMatch(EXPECT[view.id]);
      expect(main.textContent).not.toMatch(/CANARY/);
      // One h1, and no skipped heading level (axe page-has-heading-one, heading-order).
      const levels = [...main.querySelectorAll("h1,h2,h3,h4,h5,h6")].map((h) => Number(h.tagName[1]));
      expect(levels[0]).toBe(1);
      levels.forEach((l, i) => i && expect(l).toBeLessThanOrEqual(levels[i - 1] + 1));
      // Dates read as "Sun, Oct 18", never ISO (code samples excepted).
      const text = [...main.querySelectorAll("*:not(code):not(pre)")]
        .flatMap((e) => [...e.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent))
        .join(" ");
      expect(text.match(/\b\d{4}-\d{2}-\d{2}\b/g) ?? []).toEqual([]);
    });
  }

  it("switches views from the navigation", () => {
    render(<Shell plan={plan} users={users} user="alex" setUser={() => {}} initialView="plan" />);
    fireEvent.click(screen.getByRole("button", { name: "Budget" }));
    expect(screen.getByRole("heading", { level: 2 }).textContent).toBe("Budget");
  });

  it("opens the net total's options from home", () => {
    render(<Shell plan={plan} users={users} user="alex" setUser={() => {}} initialView="overview" />);
    fireEvent.click(screen.getByRole("button", { name: "All options" }));
    expect(screen.getByRole("main").textContent).toMatch(/Your boundaries/);
  });

  it("plans ahead with a what-if", () => {
    render(<Shell plan={plan} users={users} user="alex" setUser={() => {}} initialView="plan" />);
    const before = screen.getByRole("status").textContent;
    fireEvent.change(screen.getByLabelText("one-off cost"), { target: { value: "5000" } });
    expect(screen.getByRole("status").textContent).not.toBe(before);
  });
});

describe("what-if math", () => {
  const rows = [
    { month: "2026-11", paycheques: 2, income: 5000, expenses: 3000, net: 2000, start: 0, toInvest: 1000, end: 6000 },
    { month: "2026-12", paycheques: 2, income: 5000, expenses: 3000, net: 2000, start: 0, toInvest: 1000, end: 6000 },
  ];
  it("subtracts extra spending from what can be invested", () => {
    const r = applyWhatIf(rows, { spendingChange: 0.1, oneOff: 0, oneOffMonth: "2026-11" });
    expect(r.canInvest).toBe(2000 - 600);
    expect(r.firstShortfall).toBeNull();
  });
  it("finds the first month under the floor", () => {
    const r = applyWhatIf(rows, { spendingChange: 0, oneOff: 1500, oneOffMonth: "2026-11" });
    expect(r.firstShortfall).toBe("2026-11");
    expect(r.canInvest).toBe(500);
  });
});

describe("markdown", () => {
  it("never turns text into markup", () => {
    const { container } = render(
      <Markdown text={'## T\n<img src=x onerror="alert(1)"> **bold**\n| a |\n|---|\n| <b>x</b> |'} />,
    );
    expect(container.querySelector("img")).toBeNull();
    expect(container.querySelector("b")).toBeNull();
    expect(container.querySelector("strong")?.textContent).toBe("bold");
    expect(container.querySelector("td")?.textContent).toBe("<b>x</b>");
  });
});

describe("markdown strikethrough", () => {
  it("renders ~~refused~~ as struck text, never as literal tildes", () => {
    const { container } = render(<Markdown text={"A ~~refused option~~ (+$0 a year)"} />);
    expect(container.querySelector("del")?.textContent).toBe("refused option");
    expect(container.textContent).not.toContain("~~");
  });
});

// These checks are about the balance forecast. The net worth section above it has its own tests.
function withoutNetWorth(main: HTMLElement): HTMLElement {
  const copy = main.cloneNode(true) as HTMLElement;
  for (const node of copy.querySelectorAll(".networth")) node.remove();
  return copy;
}

describe("design patterns (docs/design.md)", () => {
  it("promises no 80 % range when the forecast has none (judge round 1)", () => {
    render(<Shell plan={plan} users={users} user="alex" setUser={() => {}} initialView="forecast" />);
    // The net worth section lists the stock share (80 %) as an assumption, so look only at the balance forecast.
    const balance = withoutNetWorth(screen.getByRole("main"));
    expect(balance.textContent).not.toMatch(/80 %/);
    expect(balance.textContent).toMatch(/once there are a few months of history/);
  });

  it("stacks every table on a phone, each cell labeled by its column (judge round 1)", () => {
    const { container } = render(
      <Shell plan={plan} users={users} user="alex" setUser={() => {}} initialView="privacy" />,
    );
    const wrap = container.querySelector(".table-wrap");
    expect(wrap?.classList.contains("stack")).toBe(true);
    const cells = [...container.querySelectorAll("tbody td")];
    expect(cells.length).toBeGreaterThan(0);
    expect(cells.every((td) => td.getAttribute("data-label"))).toBe(true);
  });

  it("shows the forecast's 80 % range and backtest accuracy", () => {
    const p = {
      ...plan,
      today: `${plan.forecast[0].month}-15`,
      forecast: plan.forecast.map((r) => ({ ...r, low: r.end - 1000, high: r.end + 2000 })),
      forecastAccuracy: { monthEnd: 0.75, netMonthly: 0.59, netQuarterly: 0.824 },
    };
    render(<Shell plan={p} users={users} user="alex" setUser={() => {}} initialView="forecast" />);
    expect(screen.getByLabelText(/80 percent range and money to invest each month/)).toBeTruthy();
    expect(screen.getByText("to invest")).toBeTruthy();
    expect(screen.getByText("75%", { selector: "b" })).toBeTruthy();
    expect(screen.getAllByText(/ to /).length).toBeGreaterThan(0);
    // One row per forecast month from now on, plus the header: the same months Plan ahead counts.
    const rows = withoutNetWorth(screen.getByRole("main")).querySelectorAll("tr");
    expect(rows.length).toBeLessThanOrEqual(plan.forecast.length + 1);
  });

  it("shows a month's numbers when a chart month gets keyboard focus", () => {
    render(<Shell plan={plan} users={users} user="alex" setUser={() => {}} initialView="overview" />);
    expect(screen.queryByRole("tooltip")).toBeNull();
    const chart = screen.getAllByRole("slider", { name: /arrow keys/ })[0];
    fireEvent.focus(chart);
    expect(screen.getByRole("tooltip").textContent).toMatch(/Month end/);
  });

  it("is one tab stop per chart; arrow keys move between months", () => {
    const { container } = render(
      <Shell plan={plan} users={users} user="alex" setUser={() => {}} initialView="overview" />,
    );
    expect(container.querySelectorAll(".chart [tabindex]").length).toBe(0);
    const chart = screen.getAllByRole("slider", { name: /arrow keys/ })[0];
    fireEvent.focus(chart);
    const first = screen.getByRole("tooltip").textContent;
    fireEvent.keyDown(chart, { key: "ArrowRight" });
    expect(screen.getByRole("tooltip").textContent).not.toBe(first);
    fireEvent.keyDown(chart, { key: "Home" });
    expect(screen.getByRole("tooltip").textContent).toBe(first);
  });

  it("opens every view from More on a phone", () => {
    render(<Shell plan={plan} users={users} user="alex" setUser={() => {}} initialView="overview" />);
    const more = screen.getByRole("button", { name: "More" });
    fireEvent.click(more);
    expect(screen.getByRole("button", { name: "Close" }).getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: "Privacy" }));
    expect(screen.getByRole("heading", { level: 2 }).textContent).toBe("Privacy");
    expect(screen.getByRole("button", { name: "More" }).getAttribute("aria-expanded")).toBe("false");
  });

  it("right-aligns table columns that hold only amounts", () => {
    const { container } = render(
      <Markdown text={"| Card | Per year |\n|---|---|\n| A | $1,200.00 |\n| B | $60.00 |"} />,
    );
    const cells = container.querySelectorAll("td");
    expect(cells[0].className).toBe("");
    expect(cells[1].className).toBe("num");
  });

  it("renders a line that starts with # but is not a heading as text", () => {
    const { container } = render(<Markdown text={"#1 goal: CANARY_HASH\n#####deep"} />);
    expect(container.querySelector("p")?.textContent).toContain("CANARY_HASH");
    expect(container.textContent).toContain("#####deep");
  });
});

describe("documents moved from Notion", () => {
  const pages: Record<string, string> = {
    "notion/Finances.md":
      "# Finances\n\n[Taxes](doc:notion/Finances/Taxes.md) · [site](https://example.com/x)\n\n![chart](doc:notion/Finances/chart.png) ![remote](https://example.com/a.png)\n",
    "notion/Finances/Taxes.md": "# Taxes\n\n> A quote\n\n```\ncode line\n```\n\n- [x] Filed\n",
  };
  const files: string[] = [];
  const api: DocsApi = {
    list: async (_u, q) =>
      Object.keys(pages)
        .filter((p) => !q || pages[p].toLowerCase().includes(q.toLowerCase()))
        .map((p) => ({
          path: p,
          title: p.split("/").pop()?.replace(".md", "") ?? p,
          folder: p.split("/").slice(0, -1).join("/"),
        })),
    read: async (_u, path) => ({ path, title: path, markdown: pages[path] }),
    file: async (_u, path) => {
      files.push(path);
      return "blob:fake";
    },
  };

  it("lists, opens, follows doc links and loads only local images", async () => {
    render(<Documents user="alex" api={api} />);
    fireEvent.click(await screen.findByRole("button", { name: "Finances" }));
    const site = await screen.findByRole("link", { name: "site" });
    expect(site.getAttribute("rel")).toBe("noreferrer noopener");
    expect(site.getAttribute("target")).toBe("_blank");
    await waitFor(() => expect(files).toEqual(["notion/Finances/chart.png"]));
    expect(document.querySelectorAll("img")).toHaveLength(1);
    expect(screen.getByText("remote")).toBeTruthy();
    fireEvent.click(screen.getByRole("link", { name: "Taxes" }));
    expect(await screen.findByText("code line")).toBeTruthy();
    expect(document.querySelector("blockquote")?.textContent).toBe("A quote");
  });

  it("searches the documents", async () => {
    render(<Documents user="alex" api={api} />);
    fireEvent.change(await screen.findByLabelText("search documents"), { target: { value: "quote" } });
    await waitFor(() => expect(screen.queryByRole("button", { name: "Finances" })).toBeNull());
    expect(screen.getByRole("button", { name: "Taxes" })).toBeTruthy();
  });

  it("shows how to import when there is nothing yet", async () => {
    render(<Documents user="alex" api={{ ...api, list: async () => [] }} />);
    expect(await screen.findByText(/bin\/cashcast notion import/)).toBeTruthy();
  });
});

describe("the Actions view runs the same catalog as the CLI", () => {
  const catalog = fixture.actions as unknown as Action[];

  it("lists every CLI command, with terminal-only reasons", async () => {
    const api: ActionsApi = {
      list: async () => catalog,
      run: async () => ({ action: "", argv: [], exit: 0, output: "" }),
    };
    render(<Actions user="alex" api={api} />);
    await screen.findByText("Run optimize");
    expect(screen.getAllByRole("listitem")).toHaveLength(catalog.length);
    expect(screen.getByText(/it is the web app itself/)).toBeTruthy();
  });

  it("runs an action and asks to confirm the hard-to-undo ones", async () => {
    const calls: unknown[][] = [];
    const api: ActionsApi = {
      list: async () => catalog,
      run: async (...a) => {
        calls.push(a);
        return { action: a[1], argv: ["bin/cashcast", a[1]], exit: 0, output: "Coming up" };
      },
    };
    render(<Actions user="alex" api={api} />);
    fireEvent.click(await screen.findByText("Run changes"));
    await screen.findByText(/Coming up/);
    expect(calls[0]).toEqual(["alex", "changes", { action: "list", id: "" }, false]);
    const card = screen.getByText("Run calendar").closest("li") as HTMLElement;
    expect((within(card).getByText("Run calendar") as HTMLButtonElement).disabled).toBe(false); // preview needs no confirm
    fireEvent.change(within(card).getByLabelText("action"), { target: { value: "sync" } });
    expect((within(card).getByText("Run calendar") as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(screen.getByText(/Yes, this writes your dated deadlines/));
    expect((screen.getByText("Run calendar") as HTMLButtonElement).disabled).toBe(false);
    // a yes covers one choice: switching away and back asks again
    fireEvent.change(within(card).getByLabelText("action"), { target: { value: "preview" } });
    fireEvent.change(within(card).getByLabelText("action"), { target: { value: "sync" } });
    expect((within(card).getByText("Run calendar") as HTMLButtonElement).disabled).toBe(true);
  });
});

describe("the Categories view matches MoneyWiz to cashcast and applies with a backup", () => {
  const data = fixture.moneywizCategories as unknown as MoneyWizCategories;
  const calls: { values: Record<string, string | boolean>; confirm: boolean }[] = [];
  const out = (output: string, exit = 0): ActionResult => ({ action: "moneywiz", argv: [], exit, output });
  const api: CategoriesApi = {
    load: async () => data,
    run: async (_u, _n, values, confirm) => {
      calls.push({ values, confirm });
      if (values.step === "migrate" && values.dry_run) return out("Migration 0001-web.toml: 1 add");
      if (values.step === "migrate")
        return out("Backup of the database before the change: private/data/moneywiz-backups/x");
      return out("Wrote");
    },
  };

  it("shows each MoneyWiz category beside its cashcast match, and the missing ones", async () => {
    render(<Categories user="alex" api={api} />);
    const table = await screen.findByRole("table", { name: "MoneyWiz and cashcast categories" });
    const row = within(table).getByText("Food/Groceries").closest("tr") as HTMLElement;
    expect(row.textContent).toMatch(/Food > Groceries[\s\S]*Matches/);
    expect(within(table).getByText("Old").closest("tr")?.textContent).toMatch(/Not used by cashcast/);
    expect(table.textContent).toMatch(/Food > Coffee[\s\S]*Missing in MoneyWiz/);
    expect(table.textContent).toMatch(/Suggestion/);
  });

  it("previews the picked plan, then applies only after a confirm, and shows the backup", async () => {
    calls.length = 0;
    render(<Categories user="alex" api={api} />);
    fireEvent.click(await screen.findByLabelText(/Add to MoneyWiz/));
    fireEvent.change(screen.getByLabelText("change Old"), { target: { value: "merge" } });
    fireEvent.change(screen.getByLabelText("target for Old"), { target: { value: "Food" } });
    const picked = screen.getByRole("list", { name: "picked changes" });
    expect(picked.textContent).toMatch(/Add "Food\/Coffee"[\s\S]*Merge "Old" into "Food"/);
    fireEvent.click(screen.getByRole("button", { name: "Preview plan" }));
    expect((await screen.findByLabelText("plan preview")).textContent).toMatch(/1 add/);
    expect(JSON.parse(String(calls[0].values.ops))).toEqual([
      { add: "Food/Coffee" },
      { delete: "Old", move_to: "Food" },
    ]);
    expect(calls.every((call) => !call.confirm)).toBe(true);
    const apply = screen.getByRole("button", { name: "Back up and apply" });
    fireEvent.click(apply);
    expect(await screen.findByText("private/data/moneywiz-backups/x")).toBeTruthy();
    expect(calls.at(-1)).toEqual({
      values: { action: "categories", step: "migrate", yes: true, ops: calls[0].values.ops },
      confirm: true,
    });
  });

  it("matches across parents by adding the cashcast category and merging into it", () => {
    const ops = buildOps(data, { Old: { mode: "map", value: "Food/Coffee" } }, [], []);
    expect(ops).toEqual([{ add: "Food/Coffee" }, { delete: "Old", move_to: "Food/Coffee" }]);
  });
});

describe("the Bank sync view previews every row and sends only after a confirm", () => {
  const data = fixture.bankSync as unknown as BankSyncData;
  const calls: { name: string; values: Record<string, string | boolean>; confirm: boolean }[] = [];
  const api: BankSyncApi = {
    load: async () => data,
    run: async (_u, name, values, confirm) => {
      calls.push({ name, values, confirm });
      return { action: name, argv: [], exit: 0, output: "Sent 6 links to MoneyWiz.\nMoneyWiz saved 6 of 6." };
    },
  };

  it("shows each linked account with the rows it adds, and leaves cash alone", async () => {
    render(<BankSync user="sam" api={api} />);
    const chequing = await screen.findByRole("article", { name: "Chequing" });
    expect(chequing.textContent).toMatch(/from Chequing[\s\S]*to add/);
    const rows = within(chequing).getByRole("table", { name: "rows to add to Chequing" });
    expect(within(rows).getAllByRole("row").length).toBeGreaterThan(1);
    expect(screen.getByText(/You record these by hand: Cash/)).toBeTruthy();
    expect(screen.getByText(/changes are ready/)).toBeTruthy();
  });

  it("separates statement corrections from edits left for a repair", async () => {
    const batch = structuredClone(data);
    batch.mode = "edit";
    const account = batch.accounts[0];
    Object.assign(account, {
      add: [],
      fix: [],
      readyCorrections: [{ label: "Statement correction", amount: "1.00", date: "2026-01-01" }],
      daysOld: 0,
    });
    batch.accounts[1].fix = [{ date: "2026-01-01", text: "CANARY", moneywiz: "2", bank: "3" }];
    render(<BankSync user="sam" api={{ ...api, load: async () => batch }} />);
    const row = await screen.findByRole("article", { name: account.moneywiz });
    expect(row.textContent).toContain("1 correction ready");
    expect(row.textContent).not.toContain("Up to date");
    expect(screen.getByText(/separate repair/)).toBeTruthy();
  });

  it("sends the reviewed batch with one confirmation", async () => {
    calls.length = 0;
    render(<BankSync user="sam" api={api} />);
    fireEvent.click(await screen.findByRole("button", { name: "Send to MoneyWiz" }));
    expect((await screen.findByLabelText("last result")).textContent).toMatch(/saved 6 of 6/);
    expect(calls).toEqual([
      {
        name: "moneywiz",
        values: { action: "sync", expect_edits: data.links.review, no_download: true },
        confirm: true,
      },
    ]);
  });

  it("collects fresh exports from Downloads without a confirm", async () => {
    calls.length = 0;
    render(<BankSync user="sam" api={api} />);
    fireEvent.click(await screen.findByRole("button", { name: "Collect exports from Downloads" }));
    await waitFor(() => expect(calls).toEqual([{ name: "fetch", values: { action: "collect" }, confirm: false }]));
  });

  it("names what each account needs: a pick, a fresh export, rows, or nothing", () => {
    const base = { ...data.accounts[0], readyCorrections: [] };
    expect(accountState({ ...base, conflicts: 2 }).label).toBe("2 to pick");
    expect(accountState({ ...base, conflicts: 0, daysOld: 30 }).label).toBe("Export 30 days old");
    expect(accountState({ ...base, conflicts: 0, daysOld: 1, add: [], fix: [] }).label).toBe("Up to date");
    // A monthly export is old only after 35 days.
    const monthly = { ...base, conflicts: 0, monthly: true, add: [], fix: [] };
    expect(accountState({ ...monthly, daysOld: 35 }).label).toBe("Up to date");
    expect(accountState({ ...monthly, daysOld: 36 }).label).toBe("Export 36 days old");
  });

  it("shows the ledger, a held account and the sync history, and asks a resync per account", async () => {
    calls.length = 0;
    const held = {
      ...data,
      accounts: data.accounts.map((a, i) =>
        i === 0
          ? {
              ...a,
              held: "the sync moves MoneyWiz away from the bank's balance",
              ledger: { statuses: { matched: 4, add: 2 }, lastChecked: "2026-11-02" },
              onlyInMoneywizRows: [{ date: "2026-09-10", text: "DUPLICATE", amount: "-12.00" }],
              standIn: 3,
            }
          : a,
      ),
      runs: [{ at: "2026-11-02 09:15", apply: true, sent: 3, held: 1 }],
    };
    render(<BankSync user="sam" api={{ ...api, load: async () => held }} />);
    const first = await screen.findByRole("article", { name: held.accounts[0].moneywiz });
    expect(within(first).getByText("Held")).toBeTruthy();
    expect(first.textContent).toMatch(/Last checked Mon, Nov 2 · 4 in MoneyWiz · 2 to add/);
    expect(first.textContent).toMatch(/Nothing is sent for this account/);
    expect(first.textContent).toMatch(/3 rows with no bank row get an offset/);
    expect(within(first).getByRole("table", { name: /no bank row/ })).toBeTruthy();
    const history = screen.getByRole("table", { name: "sync history" });
    expect(history.textContent).toMatch(/Sync\s*3\s*1/);
    fireEvent.click(within(first).getByRole("button", { name: "Check this account again" }));
    await waitFor(() =>
      expect(calls).toEqual([
        { name: "moneywiz", values: { action: "resync", account: held.accounts[0].moneywiz }, confirm: false },
      ]),
    );
  });

  it("explains a MoneyWiz that is not set up", async () => {
    render(<BankSync user="sam" api={{ ...api, load: async () => ({ ...data, error: "no database" }) }} />);
    expect((await screen.findByRole("alert")).textContent).toMatch(/MoneyWiz is not ready: no database/);
  });
});

describe("friendlyDates", () => {
  it("formats a real date and leaves a rolled-over one alone", () => {
    expect(friendlyDates("due 2027-03-04")).toBe("due Mar 4, 2027");
    expect(friendlyDates("id 2027-13-40")).toBe("id 2027-13-40");
  });
});

describe("round-13 design notes stay fixed", () => {
  const text = JSON.stringify(fixture);
  it("engine text: plural rows, no $0 pace, a plan sentence, signed rises", () => {
    expect(text).not.toMatch(/\(1 rows\)/);
    expect(text).not.toMatch(/at your pace of \$0\.00/);
    expect(text).not.toMatch(/plan:\*\* membership saves/);
    expect(text).toMatch(/\| \+200% \|/);
  });

  it("the top axis tick is at or above the highest value", () => {
    for (const [lo, hi] of [
      [0, 950],
      [0, 1234],
      [-300, 41000],
      [0, 1],
    ]) {
      expect(ticks(lo, hi).at(-1)).toBeGreaterThanOrEqual(hi);
    }
  });

  it("Forecast and Plan ahead name the same number of months", () => {
    render(<Shell plan={plan} users={users} user="alex" setUser={() => {}} initialView="forecast" />);
    const n = /next (\d+) months/.exec(screen.getByRole("main").textContent ?? "")?.[1];
    cleanup();
    render(<Shell plan={plan} users={users} user="alex" setUser={() => {}} initialView="plan" />);
    expect(screen.getByRole("main").textContent).toMatch(new RegExp(`over ${n} months`));
  });

  it("the Forecast says when the first month counts only what is still ahead", () => {
    // The fixture is made mid-month, so the engine marks its first month.
    expect(plan.forecast[0].partMonth?.daysLeft).toBeGreaterThan(0);
    render(<Shell plan={plan} users={users} user="alex" setUser={() => {}} initialView="forecast" />);
    expect(screen.getByText(/counts only what is still ahead of/).textContent).toMatch(/of \d+ days of spending/);
    expect(screen.getAllByText(/rest of the month/)).toHaveLength(1);
    cleanup();
    const whole = {
      ...plan,
      forecast: plan.forecast.map(({ partMonth: _part, ...row }) => row),
    } as Plan;
    render(<Shell plan={whole} users={users} user="alex" setUser={() => {}} initialView="forecast" />);
    expect(screen.queryByText(/counts only what is still ahead of/)).toBeNull();
    expect(screen.queryByText(/rest of the month/)).toBeNull();
  });

  it("a zero net-total change is neutral, not green with a plus", () => {
    const zero = {
      ...plan,
      netTotal: { ...plan.netTotal, changes: [{ days: 30, since: "2026-09-18", change: 0 }] },
    } as Plan;
    render(<Shell plan={zero} users={users} user="alex" setUser={() => {}} initialView="overview" />);
    const chip = screen.getByText(/in 30 days/);
    expect(chip.className).not.toMatch(/pos/);
    expect(chip.textContent).not.toMatch(/^\+/);
  });

  it("the net total names what moved and warns when a source is gone", () => {
    const explained = {
      ...plan,
      netTotal: {
        ...plan.netTotal,
        moved: ["CANARY-GONE: -$7,000, no longer counted (a counting change)"],
        warning: "CANARY-GONE held money and is not counted now. The drop may not be real.",
      },
    } as Plan;
    render(<Shell plan={explained} users={users} user="alex" setUser={() => {}} initialView="overview" />);
    expect(screen.getByRole("list", { name: "What moved in 30 days" }).textContent).toMatch(/no longer counted/);
    expect(screen.getByText(/may not be real/)).toBeTruthy();
  });

  it("Bank sync amounts carry a dollar sign", async () => {
    const data = fixture.bankSync as unknown as BankSyncData;
    render(<BankSync user="sam" api={{ load: async () => data, run: async () => ({}) as ActionResult }} />);
    const table = await screen.findByRole("table", { name: "rows to add to Chequing" });
    const cells = [...table.querySelectorAll("td.num")].map((c) => c.textContent ?? "");
    expect(cells.length).toBeGreaterThan(0);
    for (const c of cells) expect(c).toMatch(/^-?\$/);
  });
});

describe("groceries", () => {
  const price = (store: string, name: string, p: number) => ({
    item: "oats",
    store,
    name,
    price: p,
    was: null,
    organic: false,
    per100: p / 10,
    checked: "2026-11-20",
    link: null,
  });
  const basket = (store: string, total: number | null, missing: string[] = []) => ({
    store,
    lines: [{ item: "oats", best: price(store, `Oats at ${store}`, 4), sub: null }],
    missing,
    subtotal: 4,
    discount: 0,
    delivery: total === null ? null : total - 4,
    service: 0,
    total,
    fee_note: "no fee rule saved",
  });
  const data: GroceriesData = {
    items: [{ item: "oats", stores: 2, checked: "2026-11-20" }],
    fees: [
      {
        store: "store-a",
        delivery: 5,
        service: 1,
        free_over: 30,
        pct_off: null,
        max_off: null,
        min_order: null,
        note: "",
        checked: "2026-11-20",
      },
    ],
    months: [{ month: "2026-11", orders: 2, total: 160.25 }],
    orders: [{ day: "2026-11-15", store: "store-a", total: 60, note: "" }],
    compare: [],
    asked: [],
    freshDays: 3,
    rules: ["rules:", "  - never anchovies"],
  };

  it("reads items and ranks full baskets against the priciest", () => {
    expect(parseItems(" Oats, ,tea ")).toEqual(["oats", "tea"]);
    const below = belowPriciest([basket("a", 80), basket("b", 100), basket("c", 10, ["tea"])]);
    expect(below.get("a")).toBe(20);
    expect(below.get("b")).toBe(0);
    expect(below.has("c")).toBe(false);
  });

  it("shows spend, fees and rules, then compares the asked items", async () => {
    const asked: string[][] = [];
    const api: GroceriesApi = {
      load: async (_u, items) => {
        asked.push(items);
        return items.length ? { ...data, asked: items, compare: [basket("store-a", 9), basket("store-b", 12)] } : data;
      },
    };
    render(<Groceries user="alex" api={api} />);
    expect(await screen.findAllByText("$160.25")).toHaveLength(2);
    expect(screen.getByRole("table", { name: "store fees after memberships" }).textContent).toMatch(
      /\$5\.00 \(free over \$30\.00\) \+ \$1\.00 service/,
    );
    expect(screen.getByText(/never anchovies/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "+ oats" }));
    fireEvent.click(screen.getByRole("button", { name: "Compare" }));
    expect(await screen.findByText(/store-a: \$9\.00 · 25 % below the priciest/)).toBeTruthy();
    const fees = screen.getByLabelText("Cost breakdown at store-a");
    expect(within(fees).getByText("Delivery").nextElementSibling?.textContent).toBe("$5.00");
    expect(within(fees).getByText("Service").nextElementSibling?.textContent).toBe("$0.00");
    expect(asked.at(-1)).toEqual(["oats"]);
  });

  it("says how to start when there are no prices", async () => {
    render(<Groceries user="alex" api={{ load: async () => ({ ...data, items: [], months: [], orders: [] }) }} />);
    expect(await screen.findByText(/grocery import --from OLD\.sqlite/)).toBeTruthy();
  });
});

describe("citizenship test practice", () => {
  it("has 112 questions, each with one right answer, distinct choices and a reason", () => {
    expect(QUESTIONS).toHaveLength(112);
    for (const [topic, question, answers, why] of QUESTIONS) {
      expect(Object.keys(TOPICS)).toContain(topic);
      expect(question.length).toBeGreaterThan(10);
      expect(answers.length === 2 || answers.length === 4).toBe(true);
      expect(new Set(answers).size).toBe(answers.length);
      expect(why.length).toBeGreaterThan(10);
    }
    expect(new Set(QUESTIONS.map((q) => q[1])).size).toBe(112);
  });

  it("every topic has questions; every changing fact names its source and read date", () => {
    for (const t of Object.keys(TOPICS) as Topic[]) expect(topicQuestions(t).length).toBeGreaterThan(0);
    const changing = QUESTIONS.filter(changes);
    // The 9 office-holder answers plus the seat count (the 2012 guide still says 308).
    expect(changing).toHaveLength(10);
    // Every changing fact was read on the one day the view shows.
    const day = OFFICE_CHECKED.slice(4);
    for (const q of changing)
      expect(q[3]).toMatch(
        new RegExp(`\\b[a-z.]+\\.(ca|org)\\b.*\\bread ${day}|\\bRead on [a-z.]+\\.(ca|org) on ${day}`),
      );
    expect(topicQuestions("C").length).toBeGreaterThanOrEqual(5);
  });

  it("a changing fact, such as the seat count, tells the learner to check it again", () => {
    localStorage.clear();
    const seats = QUESTIONS.findIndex((q) => /electoral districts/.test(q[1]));
    const capital = QUESTIONS.findIndex((q) => q[1] === "What is the capital of Canada?");
    localStorage.setItem("cashcast-citizenship-missed", JSON.stringify([seats]));
    render(<CitizenshipTest />);
    fireEvent.click(screen.getByRole("button", { name: "Repeat missed questions" }));
    expect(
      screen.getByText(
        `This fact changes. It was checked on ${OFFICE_CHECKED}. Check it again in the week of your test.`,
      ),
    ).toBeTruthy();
    cleanup();
    localStorage.setItem("cashcast-citizenship-missed", JSON.stringify([capital]));
    render(<CitizenshipTest />);
    fireEvent.click(screen.getByRole("button", { name: "Repeat missed questions" }));
    expect(screen.queryByText(/This fact changes/)).toBeNull();
  });

  it("a mock test takes 20 different questions; 15 right is a pass, 14 is not", () => {
    const ids = examQuestions();
    expect(ids).toHaveLength(EXAM.questions);
    expect(new Set(ids).size).toBe(EXAM.questions);
    expect(passed(15)).toBe(true);
    expect(passed(14)).toBe(false);
  });

  it("keeps the right answer among the shuffled choices, and true or false in order", () => {
    for (let i = 0; i < QUESTIONS.length; i++) {
      const item = makeItem(i);
      expect([...item.options].sort()).toEqual([...QUESTIONS[i][2]].sort());
      expect(item.right).toBe(QUESTIONS[i][2][0]);
    }
    const tf = QUESTIONS.findIndex((q) => q[2].includes("True"));
    expect(makeItem(tf).options).toEqual(["True", "False"]);
  });

  it("practices a topic: shows the reason, and a wrong answer joins the missed list", () => {
    localStorage.clear();
    render(<CitizenshipTest />);
    fireEvent.click(screen.getByRole("button", { name: /^Justice/ }));
    const first = screen.getByRole("heading", { level: 3 }).textContent ?? "";
    const q = QUESTIONS.find((x) => x[1] === first);
    expect(q).toBeTruthy();
    const wrong = q?.[2][1] ?? "";
    fireEvent.click(screen.getByRole("button", { name: wrong }));
    expect(screen.getByText("Not right.")).toBeTruthy();
    expect(screen.getByRole("button", { name: `${q?.[2][0]} ✓` })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Back to start" }));
    expect(screen.getByText(/1 to repeat/)).toBeTruthy();
    expect(JSON.parse(localStorage.getItem("cashcast-citizenship-missed") ?? "[]")).toHaveLength(1);
  });

  /** Starts a mock test and answers `right` questions right and the rest wrong. */
  function runMock(right: number) {
    fireEvent.click(screen.getByRole("button", { name: "Start a mock test" }));
    expect(screen.getByRole("timer").textContent).toBe("45:00 left");
    for (let i = 0; i < EXAM.questions; i++) {
      const first = screen.getByRole("heading", { level: 3 }).textContent ?? "";
      const q = QUESTIONS.find((x) => x[1] === first);
      fireEvent.click(screen.getByRole("button", { name: i < right ? q?.[2][0] : q?.[2][1] }));
      expect(screen.queryByText(/Right\.|Not right\./)).toBeNull();
      fireEvent.click(screen.getByRole("button", { name: i === 19 ? "Finish and see the score" : "Next" }));
    }
  }

  it("scores a mock test of 15 right as a pass", () => {
    localStorage.clear();
    render(<CitizenshipTest now={() => 1_000_000} />);
    runMock(15);
    expect(screen.getByRole("heading", { level: 2 }).textContent).toBe("You passed this mock test");
    expect(screen.getByText("15 of 20")).toBeTruthy();
    expect(screen.getByText("Review (5)")).toBeTruthy();
    expect(screen.queryByText(/Time is up/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Back to start" }));
    expect(screen.getByText(/15 of 20, pass/)).toBeTruthy();
    expect(screen.getByText(/5 to repeat/)).toBeTruthy();
  });

  it("scores a mock test of 14 right as not a pass", () => {
    localStorage.clear();
    render(<CitizenshipTest now={() => 1_000_000} />);
    runMock(14);
    expect(screen.getByRole("heading", { level: 2 }).textContent).toBe("Not a pass yet");
    expect(screen.getByText("14 of 20")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Back to start" }));
    expect(screen.getByText(/14 of 20, not yet/)).toBeTruthy();
  });

  it("keeps the last 20 mock scores and shows the last 5", () => {
    const old = Array.from({ length: 20 }, (_, i) => ({ right: i, of: 20, day: `Day ${i}` }));
    localStorage.clear();
    localStorage.setItem("cashcast-citizenship-history", JSON.stringify(old));
    render(<CitizenshipTest now={() => 1_000_000} />);
    runMock(20);
    fireEvent.click(screen.getByRole("button", { name: "Back to start" }));
    const saved = JSON.parse(localStorage.getItem("cashcast-citizenship-history") ?? "[]");
    expect(saved).toHaveLength(20);
    expect(saved[0].day).toBe("Day 1");
    expect(saved[19].right).toBe(20);
    const list = screen.getByRole("heading", { name: "Your last mock tests" }).parentElement;
    expect(within(list as HTMLElement).getAllByRole("listitem")).toHaveLength(5);
    expect(list?.textContent).toMatch(/^Your last mock tests20 of 20, pass/);
  });

  it("a missed question leaves the list when it is answered right", () => {
    localStorage.clear();
    const i = topicQuestions("C")[0];
    localStorage.setItem("cashcast-citizenship-missed", JSON.stringify([i]));
    render(<CitizenshipTest />);
    expect(screen.getByText(/1 to repeat/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Repeat missed questions" }));
    expect(screen.getByRole("heading", { level: 3 }).textContent).toBe(QUESTIONS[i][1]);
    fireEvent.click(screen.getByRole("button", { name: QUESTIONS[i][2][0] }));
    expect(screen.getByText("Right.")).toBeTruthy();
    // The options turn disabled, so focus moves to the next control instead of the page.
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Finish" }));
    fireEvent.click(screen.getByRole("button", { name: "Finish" }));
    fireEvent.click(screen.getByRole("button", { name: "Back to start" }));
    expect(screen.getByText(/None yet/)).toBeTruthy();
    expect(localStorage.getItem("cashcast-citizenship-missed")).toBe("[]");
  });

  it("ends the mock test when the time runs out; unanswered questions count as missed", async () => {
    localStorage.clear();
    let t = 0;
    render(<CitizenshipTest now={() => t} />);
    fireEvent.click(screen.getByRole("button", { name: "Start a mock test" }));
    const first = screen.getByRole("heading", { level: 3 }).textContent ?? "";
    const q = QUESTIONS.find((x) => x[1] === first);
    fireEvent.click(screen.getByRole("button", { name: q?.[2][0] }));
    t = EXAM.minutes * 60_000 - 1;
    await waitFor(() => expect(screen.getByRole("timer").textContent).toBe("0:01 left"), { timeout: 2500 });
    t = EXAM.minutes * 60_000;
    expect(await screen.findByText("1 of 20", {}, { timeout: 2500 })).toBeTruthy();
    expect(screen.getByRole("heading", { level: 2 }).textContent).toBe("Not a pass yet");
    expect(screen.getByRole("status").textContent).toMatch(/Time is up/);
    expect(screen.getByText("Review (19)")).toBeTruthy();
    expect(JSON.parse(localStorage.getItem("cashcast-citizenship-missed") ?? "[]")).toHaveLength(19);
  });

  it("ignores saved data of the wrong shape instead of crashing", () => {
    for (const bad of ["{}", "5", '"x"', "null"]) {
      localStorage.setItem("cashcast-citizenship-missed", bad);
      localStorage.setItem("cashcast-citizenship-history", bad);
      render(<CitizenshipTest />);
      expect(screen.getByText(/None yet/)).toBeTruthy();
      cleanup();
    }
    localStorage.setItem("cashcast-citizenship-missed", JSON.stringify([1.5, "2", 3]));
    localStorage.setItem("cashcast-citizenship-history", JSON.stringify([{ right: 16, of: 20, day: "Mon" }, 7, null]));
    render(<CitizenshipTest />);
    expect(screen.getByText(/1 to repeat/)).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Your last mock tests" }).parentElement?.textContent).toMatch(
      /16 of 20/,
    );
    fireEvent.click(screen.getByRole("button", { name: "Repeat missed questions" }));
    expect(screen.getByRole("heading", { level: 3 }).textContent).toBe(QUESTIONS[3][1]);
  });

  it("still works when the browser blocks storage, and drops saved numbers past the list", () => {
    localStorage.setItem("cashcast-citizenship-missed", JSON.stringify([0, 9999, -1]));
    render(<CitizenshipTest />);
    expect(screen.getByText(/1 to repeat/)).toBeTruthy();
    cleanup();
    const get = Storage.prototype.getItem;
    const set = Storage.prototype.setItem;
    Storage.prototype.getItem = () => {
      throw new Error("blocked");
    };
    Storage.prototype.setItem = () => {
      throw new Error("blocked");
    };
    try {
      render(<CitizenshipTest />);
      expect(screen.getByText(/None yet/)).toBeTruthy();
      fireEvent.click(screen.getByRole("button", { name: /^Economy/ }));
      const first = screen.getByRole("heading", { level: 3 }).textContent ?? "";
      const q = QUESTIONS.find((x) => x[1] === first);
      fireEvent.click(screen.getByRole("button", { name: q?.[2][1] }));
      expect(screen.getByText("Not right.")).toBeTruthy();
    } finally {
      Storage.prototype.getItem = get;
      Storage.prototype.setItem = set;
      localStorage.clear();
    }
  });
});

function check(id: string, state: CheckState, extra: Partial<SyncCheck> = {}): SyncCheck {
  return {
    id,
    group: "Downloads",
    label: `Check ${id}`,
    state,
    value: "1",
    target: "0",
    measuredOn: null,
    why: "",
    next: { text: `Fix ${id}`, who: "you" },
    link: null,
    baseline: null,
    ...extra,
  };
}

function weeklyData(checks: SyncCheck[], over: Partial<WeeklyData> = {}): WeeklyData {
  const passed = checks.filter((c) => c.state === "pass").length;
  const finished = checks.length > 0 && passed === checks.length;
  return {
    user: { name: "alex", display: "Alex", province: "ON" },
    today: "2026-01-04",
    week: "2026-01-04",
    weeks: ["2026-01-04"],
    live: true,
    numbersAsOf: "2026-01-04",
    status: {
      overall: {
        finished,
        passed,
        total: checks.length,
        line: finished
          ? "Weekly sync: finished"
          : `Weekly sync: not finished, ${passed} of ${checks.length} checks pass`,
        style: finished ? "finished" : "warning",
      },
      baselineOn: null,
      checks,
    },
    notes: { today: [], restOfWeek: [], changed: [], improvements: [], checked: [], asks: [] },
    actions: { asOf: "2026-01-04", stale: false, rows: [] },
    holds: [],
    calendar: [],
    forecast: { rows: [], low: null, floor: null, accuracy: null },
    netTotal: null,
    cards: null,
    tasks: [],
    moneywiz: {},
    transfers: { rows: [] },
    pastBaseline: null,
    budgets: { rows: [] },
    fiveDay: { allVerified: true, rows: [] },
    ...over,
  } as WeeklyData;
}

/** The Weekly page's sync line: the page's own status, apart from the loading status. */
const syncLine = async () => {
  await waitFor(() => expect(document.querySelector("output.sync-line")).toBeTruthy());
  return document.querySelector("output.sync-line") as HTMLElement;
};

describe("weekly report view", () => {
  it("shows what is not finished as a card and folds the passed checks into group lines", async () => {
    const data = weeklyData([check("a", "pass"), check("b", "open")]);
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    const left = await screen.findByRole("list", { name: "Checks not finished" });
    expect(within(left).getAllByRole("listitem")).toHaveLength(1); // the open check only
    const fold = screen.getByText("1 of 2 pass, 1 open").closest("details");
    expect(fold?.open).toBe(false);
    expect(within(fold as HTMLElement).getByText(/Check a/, { selector: "li" })).toBeTruthy();
  });

  it("marks the current section in the section menu", async () => {
    const data = weeklyData([check("a", "open")]);
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    const nav = await screen.findByRole("navigation", { name: "sections of this report" });
    expect(nav.querySelectorAll('[aria-current="location"]')).toHaveLength(1);
  });

  it("shows payment decisions before status and says not finished while a check is open", async () => {
    const data = weeklyData([check("a", "pass"), check("b", "open")], {
      notes: { today: ["Pay the card"], restOfWeek: [], changed: [], improvements: [], checked: [], asks: [] },
    });
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    const line = await syncLine();
    expect(line.textContent).toBe("Weekly sync: not finished, 1 of 2 checks pass");
    expect(line.className).toContain("sync-warning");
    expect(line.className).not.toContain("sync-finished");
    const heads = screen.getAllByRole("heading", { level: 3 }).map((h) => h.textContent);
    expect(heads.slice(0, 3)).toEqual(["Pay or transfer now", "Weekly sync status", "Today"]);
  });

  it("paints the status table first while the rest of the report is still loading", async () => {
    const data = weeklyData([check("a", "pass"), check("b", "open")]);
    let release: (d: WeeklyData) => void = () => {};
    const slow = new Promise<WeeklyData>((r) => {
      release = r;
    });
    render(
      <Weekly
        user="alex"
        api={{ load: () => slow, status: async () => data.status as NonNullable<WeeklyData["status"]> }}
      />,
    );
    const line = await syncLine();
    expect(line.textContent).toBe("Weekly sync: not finished, 1 of 2 checks pass");
    expect(document.querySelector('.load-area[aria-busy="true"]')).toBeTruthy();
    release(data);
    await waitFor(() => expect(document.querySelector('.load-area[aria-busy="true"]')).toBeNull());
  });

  it("says finished only when every check passes", async () => {
    const data = weeklyData([check("a", "pass"), check("b", "pass")]);
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    const line = await syncLine();
    expect(line.textContent).toBe("Weekly sync: finished");
    expect(line.className).toContain("sync-finished");
  });

  it("never shows an unknown check as pass", async () => {
    const data = weeklyData([check("a", "unknown")]);
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    await syncLine();
    const card = screen.getByText("Check a").closest("li") as HTMLElement;
    expect(within(card).getByText(/Unknown/)).toBeTruthy();
    expect(within(card).queryByText(/^\W*Pass$/)).toBeNull();
  });

  it("names each item of a check with its count and its next step", async () => {
    const data = weeklyData([
      check("a", "open", {
        items: [
          { name: "CANARY first item", count: 6000, next: { text: "Decide CANARY first item.", who: "agent" } },
          { name: "CANARY second item", count: 3, next: { text: "Decide CANARY second item.", who: "you" } },
        ] as never,
      }),
    ]);
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    await syncLine();
    const card = screen.getByText("Check a").closest("li") as HTMLElement;
    const items = within(card).getAllByRole("listitem");
    expect(items).toHaveLength(2);
    expect(items[0].textContent).toContain("CANARY first item");
    expect(items[0].textContent).toContain("6000");
    expect(items[1].textContent).toContain("(you)");
  });

  it("shows the week start value only when a baseline exists", async () => {
    const data = weeklyData([check("a", "open", { baseline: "7" })]);
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    await syncLine();
    expect(screen.getByText(/at week start 7/)).toBeTruthy();
  });

  it("shows the week picker only with more than one week", async () => {
    const one = weeklyData([check("a", "pass")]);
    const { unmount } = render(<Weekly user="alex" api={{ load: async () => one }} />);
    await syncLine();
    expect(screen.queryByLabelText("week")).toBeNull();
    unmount();
    const many = weeklyData([check("a", "pass")], { weeks: ["2026-01-04", "2025-12-28"] });
    render(<Weekly user="alex" api={{ load: async () => many }} />);
    expect(await screen.findByLabelText("week")).toBeTruthy();
  });

  it("flags stale actions and keeps holds visible", async () => {
    const data = weeklyData([check("a", "pass")], {
      actions: {
        asOf: "2025-12-28",
        stale: true,
        rows: [{ when: "Today", action: "Move money", why: "Why", planB: "Plan B" }],
      },
      holds: [{ title: "Held item", text: "Wait for the quote" }],
    });
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    await syncLine();
    expect(screen.getByText("Held item.")).toBeTruthy();
    expect(screen.getByText("Move money")).toBeTruthy();
  });

  it("prints, and Refresh asks for a fresh read and shows a busy state", async () => {
    const asked: (boolean | undefined)[] = [];
    const data = weeklyData([check("a", "pass")]);
    const api = {
      load: (_u: string, _w?: string, refresh?: boolean) => {
        asked.push(refresh);
        // Long enough that a busy Mac still sees the busy button before the read ends.
        return new Promise<WeeklyData>((r) => setTimeout(() => r(data), 250));
      },
    };
    render(<Weekly user="alex" api={api} />);
    await syncLine();
    expect(screen.getByRole("button", { name: /Print or save as PDF/ })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Refresh/ }));
    const busy = await screen.findByRole("button", { name: /Refreshing/ });
    expect(busy.getAttribute("aria-busy")).toBe("true");
    await waitFor(() => expect(asked.length).toBe(2));
    expect(asked[0]).toBeFalsy();
    expect(asked[1]).toBe(true);
    await waitFor(() => expect(screen.getByRole("button", { name: /^Refresh$/ })).toBeTruthy());
  });

  it("shows the transfer plan once, as a table in its own section", async () => {
    const data = weeklyData([check("a", "pass")], {
      transfers: {
        rows: [
          { kind: "move", from: "hub-acct", to: "side-acct", amount: "$400", by: "2026-01-04", why: "holds $500" },
          { kind: "payment", from: "side-acct", to: "side-card", amount: "$200.00", by: "2026-01-05", why: "pay it" },
        ],
      },
    } as unknown as Partial<WeeklyData>);
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    await syncLine();
    const block = document.getElementById("report-transfers") as HTMLElement;
    expect(within(block).getByRole("heading", { name: "Transfer plan" })).toBeTruthy();
    expect(document.querySelectorAll('[aria-label="Transfer plan"]').length).toBe(1);
    const table = within(block).getByRole("table", { name: /Transfer plan/ });
    for (const h of ["From", "To", "Amount", "By", "Why"]) {
      expect(within(table).getByRole("columnheader", { name: h })).toBeTruthy();
    }
    expect(within(table).getByText("hub-acct")).toBeTruthy();
    expect(within(table).getByText("$400")).toBeTruthy();
  });

  it("says a transfer plan was not read, in plain words, when no live balance exists", async () => {
    const data = weeklyData([check("a", "pass")], {
      transfers: { rows: [], notRead: "Not read this week: the transfer plan needs live balances. Read each balance." },
    } as unknown as Partial<WeeklyData>);
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    await syncLine();
    const block = document.getElementById("report-transfers") as HTMLElement;
    expect(within(block).getByText(/needs live balances/)).toBeTruthy();
    expect(screen.queryByText(/Could not read/)).toBeNull();
    expect(screen.queryByText(/--balance/)).toBeNull();
  });

  it("names each empty note section once and says what fills it", async () => {
    const data = weeklyData([check("a", "pass")]);
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    await syncLine();
    expect(screen.queryByText(/Nothing was written/)).toBeNull();
    for (const t of [/^Today has no note yet/, /^Rest of this week has no note yet/, /^What changed has no note yet/]) {
      expect(screen.getAllByText(t).length).toBe(1);
    }
  });

  it("shows the budgets check as a table and the coverage on the status check's measure", async () => {
    const data = weeklyData([check("a", "pass")], {
      moneywiz: { accounts: 2, toAdd: 0, coverage: { percent: 99.9, since: "2026-01-01" }, rows: [] },
      budgets: {
        headers: ["Budget", "Check"],
        rows: [
          ["CANARY A", "counts every row"],
          ["CANARY B", "no category ticked"],
        ],
        summary: "1 of 2 budgets count every row of their categories.",
        notes: ["CANARY B: no category is ticked."],
      },
    } as unknown as Partial<WeeklyData>);
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    await syncLine();
    const table = screen.getByRole("table", { name: "Budgets check" });
    expect(within(table).getByRole("columnheader", { name: "Budget" })).toBeTruthy();
    expect(within(table).getByText("no category ticked")).toBeTruthy();
    expect(document.body.textContent).not.toContain("\\n");
    expect(document.body.textContent).toContain("99.9 % of MoneyWiz rows since");
    expect(document.body.textContent).not.toContain("coverage 96");
  });

  it("shows a savings sweep in the transfer plan with its yearly gain", async () => {
    const data = weeklyData([check("a", "pass")], {
      transfers: {
        rows: [
          {
            kind: "move",
            from: "hub-acct",
            to: "hub-savings",
            amount: "$10,000",
            by: "2026-01-04",
            why: "idle cash above keep: earns 3.00 % instead of 0.00 %, about $300.00 a year; same bank, instant, free",
          },
        ],
      },
    } as unknown as Partial<WeeklyData>);
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    await syncLine();
    const table = within(document.getElementById("report-transfers") as HTMLElement).getByRole("table", {
      name: /Transfer plan/,
    });
    expect(within(table).getByText("hub-savings")).toBeTruthy();
    expect(within(table).getByText(/about \$300.00 a year/)).toBeTruthy();
  });

  it("shows each MoneyWiz account against the bank, and the category count as a link", async () => {
    const data = weeklyData(
      [check("category-decisions", "open", { value: "12", link: "/#/fixcategories" }), check("b", "pass")],
      {
        moneywiz: {
          accounts: 1,
          toAdd: 0,
          coverage: { percent: 99.9, since: "2026-01-01" },
          rows: [
            {
              account: "Test Chequing",
              moneywiz: "1,200.50",
              bank: "1,000.00",
              difference: "200.50",
              off: true,
              lastDay: "2026-01-02",
              note: "",
            },
          ],
        },
      } as unknown as Partial<WeeklyData>,
    );
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    await syncLine();
    const block = document.getElementById("report-moneywiz") as HTMLElement;
    const table = within(block).getByRole("table", { name: /MoneyWiz accounts/ });
    for (const h of ["Account", "MoneyWiz", "Bank", "Difference", "Last export"]) {
      expect(within(table).getByRole("columnheader", { name: h })).toBeTruthy();
    }
    expect(within(table).getByText("200.50")).toBeTruthy();
    const link = within(block).getByRole("link", { name: /12 items need a category decision/ });
    expect(link.getAttribute("href")).toBe("/#/fixcategories");
  });

  it("says one item needs a decision, and says so when the count is unknown", async () => {
    const one = weeklyData([check("category-decisions", "open", { value: "1", link: "/#/fixcategories" })]);
    const { unmount } = render(<Weekly user="alex" api={{ load: async () => one }} />);
    expect(await screen.findByRole("link", { name: /1 item needs a category decision/ })).toBeTruthy();
    unmount();
    const none = weeklyData([check("category-decisions", "unknown", { value: "not read" })]);
    render(<Weekly user="alex" api={{ load: async () => none }} />);
    await syncLine();
    expect(screen.queryByRole("link", { name: /need a decision/ })).toBeNull();
    expect(screen.getByText(/category count was not read/i)).toBeTruthy();
  });

  it("a past week shows its stored numbers, no live numbers, and says so", async () => {
    const data = weeklyData([], {
      live: false,
      week: "2025-12-28",
      weeks: ["2026-01-04", "2025-12-28"],
      status: null,
      pastBaseline: {
        takenOn: "2025-12-28",
        rows: [{ id: "budgets", label: "Budgets that count every row", value: "6 of 6 (pass)" }],
      },
      notes: { today: ["Older note"], restOfWeek: [], changed: [], improvements: [], checked: [], asks: [] },
    } as unknown as Partial<WeeklyData>);
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    expect(await screen.findByText(/Live numbers are not kept for past weeks/)).toBeTruthy();
    expect(screen.getByText("Budgets that count every row")).toBeTruthy();
    expect(screen.getByText("6 of 6 (pass)")).toBeTruthy();
    expect(screen.getByText("Older note")).toBeTruthy();
    for (const label of ["Initial plan", "Later steps"]) {
      expect(screen.getByRole("heading", { name: `${label} · week of Dec 28, 2025` })).toBeTruthy();
    }
    expect(screen.queryByRole("heading", { name: /today|this week|last week/i })).toBeNull();
    expect(screen.queryByText(/no note yet|no checks to list yet|no fixes to list yet/i)).toBeNull();
    expect(screen.queryByText(/^(today|this week)$/i)).toBeNull();
    expect(screen.queryByText(/Weekly sync: /)).toBeNull();
    expect(screen.queryByRole("heading", { name: "Forecast" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "Cards" })).toBeNull();
  });

  it("a past week with no stored numbers says that plainly", async () => {
    const data = weeklyData([], {
      live: false,
      status: null,
      pastBaseline: null,
    } as unknown as Partial<WeeklyData>);
    render(<Weekly user="alex" api={{ load: async () => data }} />);
    expect(await screen.findByText(/No numbers were stored for this week/)).toBeTruthy();
  });
});

describe("strategy report view", () => {
  it("renders the sections and the saved plan", async () => {
    const data = {
      user: { name: "alex", display: "Alex", province: "ON" },
      today: "2026-01-04",
      sections: [{ id: "reserve", title: "Reserve", markdown: "Keep the reserve CANARYFREE" }],
      saved: null,
      actions: { asOf: "", stale: false, rows: [] },
      holds: [],
      calendar: [],
      fiveDay: { allVerified: true, rows: [] },
    } as unknown as StrategyReport;
    render(<Strategy user="alex" api={{ load: async () => data }} />);
    expect(await screen.findByText(/Strategy report/)).toBeTruthy();
    expect(await screen.findByText(/Keep the reserve/)).toBeTruthy();
  });
});

describe("one cash number", () => {
  const withCash = {
    ...plan,
    headline: { ...plan.headline, cash: { total: 34567.89, asOf: "2026-10-12" } },
  } as Plan;

  it("Home and the forecast show the same cash with the day its oldest balance was read", () => {
    for (const view of ["overview", "forecast"]) {
      render(<Shell plan={withCash} users={users} user="alex" setUser={() => {}} initialView={view} />);
      const text = screen.getByRole("main").textContent ?? "";
      expect(text, view).toMatch(/\$34,568/);
      expect(text, view).toMatch(/oldest balance read Oct 12, 2026/);
      cleanup();
    }
  });

  it("says nothing about cash when the engine knows none", () => {
    const none = { ...plan, headline: { ...plan.headline, cash: null } } as Plan;
    render(<Shell plan={none} users={users} user="alex" setUser={() => {}} initialView="forecast" />);
    expect(screen.getByRole("main").textContent).not.toMatch(/Opening cash/);
  });
});

describe("investing labels", () => {
  it("shows what can be invested today and the forecast total as two facts", async () => {
    const two = { ...plan, headline: { ...plan.headline, investToday: 0, investNote: null } };
    await act(async () => {
      render(<Shell plan={two} users={users} user="alex" setUser={() => {}} initialView="overview" />);
    });
    expect(screen.getByText("Cash limit today")).toBeTruthy();
    expect(document.body.textContent).toMatch(/Forecast to invest by \w{3} \d{4}/);
  });

  it("never shows a negative zero", () => {
    expect(money(-0.2)).toBe("$0");
    expect(money(-0.6)).toBe("-$1");
  });

  it("draws and names the floor plus margin", async () => {
    const kept = { ...plan, headline: { ...plan.headline, forecastFloor: 8074.5 } };
    await act(async () => {
      render(<Shell plan={kept} users={users} user="alex" setUser={() => {}} initialView="forecast" />);
    });
    expect(document.body.textContent).toMatch(/floor plus margin \$8,07/);
  });
});

describe("weekly report opens fast", () => {
  // Today at 09:41 in the reader's zone, so the line shows the time only.
  const readAt = (() => {
    const d = new Date();
    d.setHours(9, 41, 0, 0);
    return d.toISOString();
  })();
  const daysAgo = (n: number) => {
    const d = new Date();
    d.setDate(d.getDate() - n);
    d.setHours(14, 2, 0, 0);
    return d.toISOString();
  };
  const textParts = (data: WeeklyData) => ({
    today: data.today,
    week: data.week,
    weeks: data.weeks,
    live: true,
    notes: { ...data.notes, today: ["Text from the profile"] },
    actions: data.actions,
    holds: [],
    calendar: [],
  });

  it("shows the kept report at once, labelled with its time, then swaps in the fresh one in place", async () => {
    const old = weeklyData([check("a", "open")], {
      notes: { today: ["Old note"], restOfWeek: [], changed: [], improvements: [], checked: [], asks: [] },
    });
    const fresh = weeklyData([check("a", "pass")], {
      notes: { today: ["New note"], restOfWeek: [], changed: [], improvements: [], checked: [], asks: [] },
    });
    let release: (d: WeeklyData) => void = () => {};
    const slow = new Promise<WeeklyData>((r) => {
      release = r;
    });
    render(
      <Weekly
        user="alex"
        api={{ load: () => slow, kept: async () => ({ kept: { readAt, older: false }, report: old }) }}
      />,
    );
    await screen.findByText("Old note");
    expect(document.body.textContent).toMatch(/Read at \d{1,2}:\d{2}.*, refreshing…/);
    expect(document.body.textContent).toMatch(/measured at \d{1,2}:\d{2}.*, not now/);
    const block = document.getElementById("report-today");
    release(fresh);
    await screen.findByText("New note");
    // The page was updated in place: the same block, so the scroll position holds.
    expect(document.getElementById("report-today")).toBe(block);
    expect(document.body.textContent).not.toMatch(/refreshing…/);
    expect(document.body.textContent).not.toMatch(/not now/);
    expect(document.body.textContent).toMatch(/Read at \d{1,2}:\d{2}/);
  });

  it("labels a kept report older data when an input changed since", async () => {
    const old = weeklyData([check("a", "pass")]);
    render(
      <Weekly
        user="alex"
        api={{ load: () => new Promise(() => {}), kept: async () => ({ kept: { readAt, older: true }, report: old }) }}
      />,
    );
    await screen.findByText(/Older data, read at \d{1,2}:\d{2}/);
    // The cause can be a new day or a new engine build, so the line names none.
    expect(document.body.textContent).toMatch(/Older data, read at [^.]*\. Refreshing…/);
    expect(document.body.textContent).not.toMatch(/your files changed/);
  });

  it("shows the date too when the kept report was read on another day", async () => {
    const old = weeklyData([check("a", "pass")]);
    render(
      <Weekly
        user="alex"
        api={{
          load: () => new Promise(() => {}),
          kept: async () => ({ kept: { readAt: daysAgo(2), older: false }, report: old }),
        }}
      />,
    );
    const day = new Date(daysAgo(2)).toLocaleDateString([], { day: "numeric", month: "short" });
    await screen.findByText(new RegExp(`Read at ${day}, \\d{1,2}:\\d{2}`));
    expect(document.body.textContent).toMatch(new RegExp(`measured at ${day}, \\d{1,2}:\\d{2}.*, not now`));
    expect(clock(readAt)).toMatch(/^\d{1,2}:\d{2}/);
  });

  it("keeps saying older data when the refresh fails on an older kept report", async () => {
    const old = weeklyData([check("a", "pass")]);
    render(
      <Weekly
        user="alex"
        api={{
          load: async () => {
            throw new Error("MoneyWiz is locked");
          },
          kept: async () => ({ kept: { readAt, older: true }, report: old }),
        }}
      />,
    );
    await screen.findByText(/The refresh did not finish/);
    expect(document.body.textContent).toMatch(/Older data, read at [^.]*\. The refresh did not finish/);
  });

  it("says the refresh did not finish when it fails, and keeps the last good report", async () => {
    const old = weeklyData([check("a", "pass")], {
      notes: { today: ["Old note"], restOfWeek: [], changed: [], improvements: [], checked: [], asks: [] },
    });
    render(
      <Weekly
        user="alex"
        api={{
          load: async () => {
            throw new Error("MoneyWiz is locked");
          },
          kept: async () => ({ kept: { readAt, older: false }, report: old }),
        }}
      />,
    );
    await screen.findByText(/The refresh did not finish/);
    expect(screen.getByText("Old note")).toBeTruthy();
    expect(screen.getByText(/MoneyWiz is locked/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
  });

  it("shows the profile's text parts first when nothing is kept", async () => {
    const data = weeklyData([check("a", "pass")]);
    let release: (d: WeeklyData) => void = () => {};
    const slow = new Promise<WeeklyData>((r) => {
      release = r;
    });
    render(
      <Weekly user="alex" api={{ load: () => slow, kept: async () => null, text: async () => textParts(data) }} />,
    );
    await screen.findByText("Text from the profile");
    for (const h of ["Today", "Rest of this week", "What changed since last week", "Improvements made this week"]) {
      expect(screen.getByRole("heading", { name: h })).toBeTruthy();
    }
    expect(document.querySelector("output.sync-line")).toBeNull();
    release(data);
    await syncLine();
    expect(screen.queryByText("Text from the profile")).toBeNull();
  });

  it("puts the early status table under the text parts, so its arrival moves nothing", async () => {
    const data = weeklyData([check("a", "open")]);
    render(
      <Weekly
        user="alex"
        api={{
          load: () => new Promise(() => {}),
          kept: async () => null,
          text: async () => textParts(data),
          status: async () => data.status as NonNullable<WeeklyData["status"]>,
        }}
      />,
    );
    await screen.findByText("Text from the profile");
    const line = await syncLine();
    const text = screen.getByText("Text from the profile");
    expect(text.compareDocumentPosition(line) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("a fresh read never shows the kept report again after Refresh", async () => {
    const old = weeklyData([check("a", "open")], {
      notes: { today: ["Old note"], restOfWeek: [], changed: [], improvements: [], checked: [], asks: [] },
    });
    const fresh = weeklyData([check("a", "pass")]);
    let keptCalls = 0;
    render(
      <Weekly
        user="alex"
        api={{
          load: async () => fresh,
          kept: async () => {
            keptCalls++;
            return { kept: { readAt, older: false }, report: old };
          },
        }}
      />,
    );
    await waitFor(() => expect(screen.getAllByRole("status")).toHaveLength(1));
    fireEvent.click(await screen.findByRole("button", { name: /^Refresh$/ }));
    await waitFor(() => expect(screen.getByRole("button", { name: /^Refresh$/ })).toBeTruthy());
    expect(keptCalls).toBe(1);
    expect(screen.queryByText("Old note")).toBeNull();
  });
});
