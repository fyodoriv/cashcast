import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  ActionResult,
  FixMatch,
  FixRow,
  FixRows,
  FixSettled,
  FixStageRequest,
  MoneyWizCategories,
  OpenTransfers,
  TransferPair,
} from "../types";
import {
  FixCategories,
  type FixCategoriesApi,
  TransferCards,
  headline,
  monthBuckets,
  pairMoves,
  summarize,
} from "../views/FixCategories";
import fixture from "./fixture.json";

// Picks are kept in this browser: each test starts with none.
beforeEach(() => localStorage.clear());
afterEach(cleanup);

const CANARY = "CANARY";
const row = (pk: number, over: Partial<FixRow> = {}): FixRow => ({
  pk,
  gid: `g${pk}`,
  entity: "DepositTransaction",
  day: `2026-03-0${pk}`,
  account: `Acct ${CANARY}`,
  text: `Shop ${CANARY}`,
  memo: "",
  cents: 1000 * pk,
  currency: "CAD",
  category: "Return",
  category_kind: 2,
  suggested: null,
  why: null,
  group: "refund-in-income",
  ...over,
});

const rows: FixRow[] = [
  row(1, { suggested: "Food/Groceries", why: "same payee, earlier purchase in Food/Groceries" }),
  // Older than row 1: the list is newest first, as the engine sends it.
  row(2, { text: `Other ${CANARY}`, day: "2026-02-20" }),
  row(3, { text: `Other ${CANARY}`, group: "uncategorized", category: "" }),
  row(4, { text: `Shop ${CANARY}`, group: "uncategorized", category: "", category_kind: null }),
];
const data: FixRows = {
  decisions: 4,
  groups: [
    {
      word: "refund-in-income",
      title: "Refunds filed under an income category",
      count: 2,
      status: "needs-decision",
      note: "n",
    },
    { word: "uncategorized", title: "Rows with no category", count: 2, status: "needs-decision", note: "n" },
  ],
  rows,
};
const cats = fixture.moneywizCategories as unknown as MoneyWizCategories;

function setup(over: Partial<FixCategoriesApi> = {}) {
  const calls = {
    stage: [] as FixStageRequest[],
    run: [] as { values: Record<string, string | boolean>; confirm: boolean }[],
  };
  const out = (output: string, exit = 0): ActionResult => ({ action: "moneywiz", argv: [], exit, output });
  const api: FixCategoriesApi = {
    load: async () => data,
    categories: async () => cats,
    transfers: async () => ({ pairs: [] }),
    stage: async (_u, req) => {
      calls.stage.push(req);
      return { edits: req.edits.length, remembered: req.accepted.length };
    },
    run: async (_u, _n, values, confirm) => {
      calls.run.push({ values, confirm });
      return values.dry_run
        ? out("2 rows will change")
        : out("Backup of the database before the change: private/data/x\nVerified 2 of 2 edits");
    },
    ...over,
  };
  render(<FixCategories user="alex" api={api} />);
  return calls;
}

const counter = () => screen.getByRole("status", { name: "progress" }).textContent;
const table = () => screen.findByRole("table", { name: "Rows to fix" });

describe("the Fix categories view", () => {
  it("shows the groups, each row, and a left and done counter", async () => {
    setup();
    const t = await table();
    expect(within(t).getAllByRole("row")).toHaveLength(1 + 4);
    expect(screen.getByRole("button", { name: /Refunds/ }).textContent).toMatch(/2/);
    expect(counter()).toMatch(/4 left/);
    expect(counter()).toMatch(/0 done/);
    fireEvent.click(screen.getByRole("button", { name: /No category/ }));
    expect(within(await table()).getAllByRole("row")).toHaveLength(1 + 2);
  });

  it("pre-selects the suggestion with its why line, and Enter accepts it", async () => {
    setup();
    const t = await table();
    fireEvent.click(screen.getByRole("button", { name: /Refunds/ }));
    expect(t.textContent).toMatch(/Food\/Groceries/);
    expect(t.textContent).toMatch(/same payee, earlier purchase/);
    fireEvent.keyDown(screen.getByRole("group", { name: "Fix rows" }), { key: "Enter" });
    expect(counter()).toMatch(/3 left/);
    expect(counter()).toMatch(/1 done/);
  });

  it("moves with the arrow keys and opens the picker on a letter key", async () => {
    setup();
    await table();
    const box = screen.getByRole("group", { name: "Fix rows" });
    fireEvent.keyDown(box, { key: "ArrowDown" });
    fireEvent.keyDown(box, { key: "c" });
    const input = (await screen.findByRole("combobox", { name: "Category" })) as HTMLInputElement;
    fireEvent.change(input, { target: { value: "groc" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(counter()).toMatch(/1 done/);
    expect(screen.queryByRole("combobox", { name: "Category" })).toBeNull();
    expect((await screen.findAllByText("Food/Groceries")).length).toBeGreaterThan(0);
  });

  it("leaves a row as is, or says it is not a refund, and remembers both with a reason", async () => {
    const calls = setup();
    await table();
    fireEvent.click(screen.getAllByRole("button", { name: "Leave as is" })[0]);
    fireEvent.click(screen.getAllByRole("button", { name: "Not a refund" })[0]);
    expect(counter()).toMatch(/2 done/);
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() => expect(calls.run).toHaveLength(0));
    fireEvent.click(screen.getByRole("button", { name: "Save decisions" }));
    await waitFor(() => expect(calls.stage.length).toBeGreaterThan(0));
    const last = calls.stage.at(-1) as FixStageRequest;
    expect(last.edits).toEqual([]);
    expect(last.accepted.map((a) => a.reason).sort()).toEqual(["leave as is", "not a refund"]);
  });

  it("applies one pick to every open row with the same payee in this group", async () => {
    setup({
      load: async () => ({
        ...data,
        rows: [row(1, { suggested: "Food/Groceries" }), row(5), row(4, { group: "uncategorized", category: "" })],
      }),
    });
    await table();
    fireEvent.click(screen.getAllByRole("button", { name: "Use Food/Groceries" })[0]);
    fireEvent.click(await screen.findByRole("button", { name: /Same answer for the 1 other open row/ }));
    expect(counter()).toMatch(/2 done/);
  });

  it("previews, asks for a confirm showing the exact change, applies, and shows Verified and the backup", async () => {
    const calls = setup();
    await table();
    fireEvent.click(screen.getByRole("button", { name: /Refunds/ }));
    fireEvent.keyDown(screen.getByRole("group", { name: "Fix rows" }), { key: "Enter" });
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    expect((await screen.findByLabelText("preview")).textContent).toMatch(/2 rows will change/);
    expect(calls.stage[0].edits).toEqual([
      {
        gid: "g1",
        account: `Acct ${CANARY}`,
        day: "2026-03-01",
        cents: 1000,
        text: `Shop ${CANARY}`,
        category: "Food/Groceries",
      },
    ]);
    expect(calls.run[0]).toEqual({ values: { action: "edit", dry_run: true }, confirm: false });
    const confirm = screen.getByRole("group", { name: "confirm apply" });
    expect(confirm.textContent).toMatch(/1 row.*Food\/Groceries/);
    const go = within(confirm).getByRole("button", { name: "Back up and apply" }) as HTMLButtonElement;
    expect(go.disabled).toBe(false);
    fireEvent.click(go);
    expect((await screen.findByLabelText("result")).textContent).toMatch(/Verified 2 of 2/);
    expect(screen.getByText("private/data/x")).toBeTruthy();
    expect(calls.run.at(-1)).toEqual({ values: { action: "edit" }, confirm: true });
  });

  it("summarizes picks by category in plain words", () => {
    expect(summarize([{ category: "A/B" }, { category: "A/B" }, { category: "C" }])).toEqual([
      "2 rows → A/B",
      "1 row → C",
    ]);
  });

  it("shows the engine's error instead of rows", async () => {
    setup({ load: async () => ({ ...data, error: "MoneyWiz is closed" }) });
    expect((await screen.findByRole("alert")).textContent).toMatch(/MoneyWiz is closed/);
  });
});

const grp = (word: string, count: number, title = word) => ({
  word,
  title,
  count,
  status: "needs-decision" as const,
  note: "n",
});
const wide: FixRows = {
  decisions: 9,
  groups: [
    grp("own-move-candidate", 2, "Moves"),
    grp("outlier-month", 2, "Months"),
    grp("off-net-worth", 7, "Accounts"),
  ],
  rows: [
    row(11, {
      day: "2026-03-05",
      group: "own-move-candidate",
      cents: -5000,
      account: "Acct A",
      text: "out CANARY",
      suggested: "transfer",
      matched: row(12, { day: "2026-03-06", account: "Acct B", cents: 5000, text: "in CANARY" }),
      category: "",
    }),
    row(12, {
      day: "2026-03-06",
      group: "own-move-candidate",
      cents: 5000,
      account: "Acct B",
      text: "in CANARY",
      suggested: "transfer",
      matched: row(11, { day: "2026-03-05", account: "Acct A", cents: -5000, text: "out CANARY" }),
      category: "",
    }),
    row(13, { group: "outlier-month", category: "Food", category_kind: 1, day: "2026-02-03" }),
    row(14, { group: "outlier-month", category: "Food", category_kind: 1, day: "2026-02-20" }),
  ],
  off_net_worth_accounts: [
    { account: "Card CANARY", kind: "card", rows: 4, needs_decision: true },
    { account: "Bank CANARY", kind: "bank", rows: 3, needs_decision: true },
  ],
};

describe("group-level decisions", () => {
  const open = (name: RegExp) => fireEvent.click(screen.getByRole("button", { name }));

  it("shows one number for what is left, and says where the check's other rows are", async () => {
    setup({ load: async () => wide });
    await screen.findByRole("status", { name: "progress" });
    expect(counter()).toMatch(/6 left/);
    expect(screen.queryByText(/items need a decision/)).toBeNull();
    expect(document.body.textContent).toMatch(
      /The check counts 9 rows\. 4 are listed here; the others sit in 2 accounts/,
    );
  });

  it("settles an account group with one pick: count it (MoneyWiz edit) or leave it out (remembered)", async () => {
    const calls = setup({
      load: async () => wide,
      stage: async (_u, req) => {
        calls.stage.push(req);
        return {
          edits: req.edits.length,
          remembered: 0,
          accounts: req.accounts?.length ?? 0,
          accounts_file: "/x/a.toml",
        };
      },
    });
    await screen.findByRole("status", { name: "progress" });
    open(/Accounts/);
    const t = await screen.findByRole("table", { name: "Accounts left out of net worth" });
    fireEvent.click(within(t).getByRole("button", { name: /Count this account \(4 rows\)/ }));
    fireEvent.click(within(t).getByRole("button", { name: /Stop asking, keep its rows \(3 rows\)/ }));
    expect(counter()).toMatch(/2 done/);
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await screen.findByLabelText("preview");
    expect(calls.stage[0].accounts).toEqual([{ name: "Card CANARY", net_worth: true }]);
    expect(calls.run[0].values).toEqual({ action: "edit", dry_run: true, accounts_file: "/x/a.toml" });
    const confirm = screen.getByRole("group", { name: "confirm apply" });
    expect(confirm.textContent).toMatch(/1 account counted in net worth/);
    fireEvent.click(within(confirm).getByRole("button", { name: "Back up and apply" }));
    await waitFor(() => expect(calls.stage.length).toBe(2));
    expect(calls.run.at(-1)).toEqual({ values: { action: "edit", accounts_file: "/x/a.toml" }, confirm: true });
    expect(calls.stage[1].accepted_accounts).toEqual([{ account: "Bank CANARY", reason: "stop asking" }]);
  });

  it("calls a whole outlier month real with one click, and remembers every row in it", async () => {
    const calls = setup({ load: async () => wide });
    await screen.findByRole("status", { name: "progress" });
    open(/months/);
    fireEvent.click(await screen.findByRole("button", { name: /This is real: 2026-02 Food/ }));
    expect(counter()).toMatch(/2 done/);
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    fireEvent.click(await screen.findByRole("button", { name: "Save decisions" }));
    await waitFor(() => expect(calls.stage.length).toBe(1));
    expect(calls.stage[0].accepted).toEqual([
      { gid: "g13", reason: "this is real" },
      { gid: "g14", reason: "this is real" },
    ]);
  });

  it("pairs reciprocal matches: one transfer, or two separate rows", async () => {
    const calls = setup({ load: async () => wide });
    await screen.findByRole("status", { name: "progress" });
    open(/Moves/);
    fireEvent.click(await screen.findByRole("button", { name: /Yes, one transfer: Acct A to Acct B/ }));
    expect(counter()).toMatch(/2 done/);
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() => expect(calls.stage.length).toBe(1));
    // One real link, from the first row: never only remembered.
    expect(calls.stage[0].edits).toEqual([
      {
        gid: "g11",
        account: "Acct A",
        day: "2026-03-05",
        cents: -5000,
        text: "out CANARY",
        category: "",
        transfer_with: "Acct B",
        other_gid: "g12",
      },
    ]);
    expect(calls.stage[0].accepted).toEqual([]);
  });

  it("accepts every suggested refund category at once", async () => {
    setup({
      load: async () => ({ ...data, rows: [row(21, { suggested: "A/B" }), row(22, { suggested: "C" }), row(23)] }),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Accept all 2 suggestions" }));
    // Nothing is decided before the final button.
    expect(counter()).toMatch(/0 done/);
    const preview = screen.getByRole("group", { name: "accept preview" });
    expect(preview.textContent).toMatch(/1 row → A\/B/);
    expect(preview.textContent).toMatch(/1 row → C/);
    fireEvent.click(within(preview).getByRole("button", { name: "Use the 2 suggestions" }));
    expect(counter()).toMatch(/2 done/);
    expect(screen.queryByRole("group", { name: "accept preview" })).toBeNull();
  });

  it("leaves a row out of accept-all when its box is unticked, and cancel changes nothing", async () => {
    setup({
      load: async () => ({
        ...data,
        groups: [{ ...data.groups[1], word: "uncategorized", count: 3 }],
        rows: [
          row(21, { group: "uncategorized", suggested: "A/B" }),
          row(22, { group: "uncategorized", suggested: "A/B" }),
          row(23, { group: "uncategorized", suggested: "C" }),
        ],
      }),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Accept all 3 suggestions" }));
    const preview = screen.getByRole("group", { name: "accept preview" });
    expect(preview.textContent).toMatch(/2 rows → A\/B/);
    fireEvent.click(within(preview).getByRole("checkbox", { name: /→ C/ }));
    expect(preview.textContent).toMatch(/2 rows → A\/B/);
    expect(preview.textContent).not.toMatch(/row → C/);
    fireEvent.click(within(preview).getByRole("button", { name: "Cancel" }));
    expect(counter()).toMatch(/0 done/);
    fireEvent.click(screen.getByRole("button", { name: "Accept all 3 suggestions" }));
    fireEvent.click(
      within(screen.getByRole("group", { name: "accept preview" })).getByRole("checkbox", { name: /→ C/ }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Use the 2 suggestions" }));
    expect(counter()).toMatch(/2 done/);
  });

  it("finds pairs and month buckets", () => {
    const a = row(1, { cents: -100, account: "A", day: "2026-03-01" });
    const b = row(2, { cents: 100, account: "B", day: "2026-03-05" });
    const c = row(3, { cents: 100, account: "B", day: "2026-04-05" });
    const out = { ...a, suggested: "transfer", matched: b };
    const inn = { ...b, suggested: "transfer", matched: a };
    expect(pairMoves([a, b, c])).toEqual([]);
    expect(pairMoves([out, b])).toEqual([]);
    expect(pairMoves([out, { ...inn, matched: c }])).toEqual([]);
    expect(pairMoves([out, inn, c]).map(([x, y]) => [x.pk, y.pk])).toEqual([[1, 2]]);
    expect(monthBuckets([a, b, c]).map((x) => x.rows.length)).toEqual([2, 1]);
  });
});

describe("detail, year filter, sort, paging and speed", () => {
  const uncat = (pk: number, over: Partial<FixRow> = {}) =>
    row(pk, { group: "uncategorized", category: "", category_kind: null, ...over });
  const group = (count: number, years?: Record<string, number>) => ({
    ...grp("uncategorized", count, "Rows with no category"),
    years,
  });
  const many = (n: number): FixRow[] =>
    Array.from({ length: n }, (_, i) =>
      uncat(1000 + i, { day: `${2022 + (i % 4)}-0${1 + (i % 9)}-10`, text: `Payee ${i} ${CANARY}` }),
    );
  const bodyRows = async () =>
    within(await table())
      .getAllByRole("row")
      .slice(1);

  it("shows the full date with its year, never a bare month and day", async () => {
    setup({ load: async () => ({ decisions: 1, groups: [group(1)], rows: [uncat(1, { day: "2024-03-04" })] }) });
    expect((await table()).textContent).toMatch(/Mar 4, 2024/);
  });

  it("tells the story of the row: what happened, the evidence, and the purchase a refund may undo", async () => {
    const flagged = row(1, {
      day: "2025-06-09",
      group: "refund-in-income",
      category: "Return",
      suggested: "Gadgets",
      why: "an earlier purchase with the same payee words",
      matched: {
        day: "2025-06-01",
        account: `Other acct ${CANARY}`,
        text: `GADGETSHOP ${CANARY}`,
        cents: -2500,
        currency: "CAD",
      },
      story: {
        what: `Money came in to Acct ${CANARY}: Shop ${CANARY}.`,
        others: [],
        no_other: `Bank ${CANARY} has rows only up to Jun 1, 2025, so the other side may not be downloaded yet.`,
        before: [{ day: "2025-05-01", cents: -900, currency: "CAD", category: "Food" }],
        before_counts: [{ category: "Food", count: 2 }],
        effects: [{ choice: "leave", text: "Nothing changes in MoneyWiz. The row counts as before." }],
        usual: null,
      },
    });
    setup({
      load: async () => ({
        decisions: 1,
        groups: [{ ...grp("refund-in-income", 1, "Refunds in income"), note: "A refund belongs with what it undoes." }],
        rows: [flagged],
      }),
    });
    const text = (await table()).textContent ?? "";
    expect(text).not.toMatch(/Flagged:/);
    expect(screen.getByText(/A refund belongs with what it undoes/)).toBeTruthy();
    expect(text).toMatch(/Now: Return/);
    expect(text).toMatch(/Probably a refund for GADGETSHOP CANARY, bought Jun 1, 2025 for \$25\.00\./);
    expect(text).not.toMatch(/Money came in to/);
    expect(text).not.toMatch(/may not be downloaded yet/);
    expect(text).toMatch(/Same payee before: Food ×2/);
    expect(text).toMatch(/Show more/);
    expect(text).toMatch(/keeps it counting as income/);
  });

  it("puts the item count and the year range in the group header and the tab", async () => {
    setup({
      load: async () => ({
        decisions: 3,
        groups: [group(3, { "2023": 2, "2026": 1 })],
        rows: [uncat(1, { day: "2023-01-02" }), uncat(2, { day: "2023-05-02" }), uncat(3, { day: "2026-02-02" })],
      }),
    });
    await table();
    expect(screen.getByRole("heading", { name: /No category/ }).textContent).toMatch(/3 items.*2023–2026/);
    expect(screen.getByRole("button", { name: /No category/ }).textContent).toMatch(/2023–2026/);
  });

  it("filters by year", async () => {
    setup({ load: async () => ({ decisions: 8, groups: [group(8)], rows: many(8) }) });
    expect(await bodyRows()).toHaveLength(8);
    fireEvent.change(screen.getByRole("combobox", { name: "Year" }), { target: { value: "2023" } });
    const shown = await bodyRows();
    expect(shown).toHaveLength(2);
    for (const r of shown) expect(r.textContent).toMatch(/2023/);
  });

  it("sorts by date, newest first by default", async () => {
    setup({ load: async () => ({ decisions: 8, groups: [group(8)], rows: many(8) }) });
    expect((await bodyRows())[0].textContent).toMatch(/2025/);
    fireEvent.change(screen.getByRole("combobox", { name: "Sort" }), { target: { value: "oldest" } });
    expect((await bodyRows())[0].textContent).toMatch(/2022/);
  });

  it("renders 50 rows at first and loads 50 more on request", async () => {
    setup({ load: async () => ({ decisions: 120, groups: [group(120)], rows: many(120) }) });
    expect(await bodyRows()).toHaveLength(50);
    fireEvent.click(screen.getByRole("button", { name: "Show 50 more (70 left)" }));
    expect(await bodyRows()).toHaveLength(100);
    fireEvent.click(screen.getByRole("button", { name: "Show 20 more (20 left)" }));
    expect(await bodyRows()).toHaveLength(120);
    expect(screen.queryByRole("button", { name: /Show .* more/ })).toBeNull();
  });

  it("shows what it reads after 0.3 s, not before, and keeps the placeholder's room", async () => {
    setup({ load: () => new Promise(() => {}) });
    expect(screen.queryByText(/Reading your MoneyWiz rows and bank files/)).toBeNull();
    expect(await screen.findByText(/Reading your MoneyWiz rows and bank files/)).toBeTruthy();
    expect(document.querySelector(".load-area")?.getAttribute("aria-busy")).toBe("true");
  });

  it("says in one sentence when the rows cannot be read, with Try again", async () => {
    let n = 0;
    setup({
      load: async () => {
        n++;
        if (n === 1) throw new Error("MoneyWiz is closed");
        return { decisions: 1, groups: [group(1)], rows: many(1) };
      },
    });
    expect(await screen.findByText("Could not read your MoneyWiz rows.")).toBeTruthy();
    expect(screen.getByText("MoneyWiz is closed")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await bodyRows()).toHaveLength(1);
  });

  it("paints a 2,000-row group in under a second", async () => {
    const start = performance.now();
    setup({ load: async () => ({ decisions: 2000, groups: [group(2000)], rows: many(2000) }) });
    expect(await bodyRows()).toHaveLength(50);
    const ms = performance.now() - start;
    console.info(`first paint, 2000 rows: ${Math.round(ms)} ms`);
    expect(ms).toBeLessThan(1000);
  });
});

const pair = (over: Partial<TransferPair> = {}): TransferPair => ({
  key: `Bank ${CANARY} / Card ${CANARY}`,
  a: `Bank ${CANARY}`,
  b: `Card ${CANARY}`,
  gap_cents: 20000,
  rows: 1,
  months: ["2026-03"],
  reason: "the other half is a plain row in Card (counted as spending)",
  open: true,
  accepted: null,
  ours: false,
  lines: [
    {
      day: "2026-03-01",
      account: `Bank ${CANARY}`,
      cents: 20000,
      currency: "CAD",
      text: `MOVE ${CANARY}77`,
      bank_description: { day: "2026-03-02", text: `ISSUER ${CANARY}15` },
      trace: "MoneyWiz links it to a row with another amount.",
      linked: { account: `Card ${CANARY}`, day: "2026-03-03", cents: -19000, currency: "USD", text: `PAY ${CANARY}88` },
    },
  ],
  ...over,
});

const LEFT = "2026-10-18: gap=200.00 rows=1 months=2026-03 left as it is";

describe("Transfers to check", () => {
  /** A server that keeps its own state: leave and undo change what the next read says. */
  const server = (pairs: TransferPair[], over: Partial<FixCategoriesApi> = {}, saves = true) => {
    let current = pairs;
    const runs: { values: Record<string, string | boolean>; confirm: boolean }[] = [];
    setup({
      transfers: async (): Promise<OpenTransfers> => ({ pairs: current }),
      run: async (_u, _n, values, confirm) => {
        runs.push({ values, confirm });
        if (saves)
          current = current.map((p) =>
            p.key === values.pair
              ? { ...p, open: !!values.undo, accepted: values.undo ? null : LEFT, ours: !values.undo }
              : p,
          );
        return { action: "moneywiz", argv: [], exit: 0, output: "ok" };
      },
      ...over,
    });
    return { run: runs, stage: [] as FixStageRequest[] };
  };
  const tab = () => screen.findByRole("button", { name: /Transfers to check/ });

  const expandOptions = async () => {
    for (const control of await screen.findAllByText("Options for this account group")) fireEvent.click(control);
  };

  it("shows bank evidence and the existing MoneyWiz link without implying every row is related", async () => {
    server([pair(), pair({ key: "X / Y", a: "X", b: "Y", lines: [] })]);
    fireEvent.click(await tab());
    const cards = await screen.findByRole("list", { name: "Transfers to check" });
    expect(cards.querySelectorAll(".transfer-card")).toHaveLength(2);
    expect(cards.textContent).toContain("Bank description · Mar 2, 2026");
    expect(cards.textContent).toContain(`ISSUER ${CANARY}15`);
    const text = cards.textContent ?? "";
    expect(text).not.toMatch(/the other half is a plain row in Card/);
    expect(text).toContain("Some transaction details are missing");
    expect(text).toMatch(/Mar 1, 2026/);
    expect(text).toMatch(/\$200\.00/);
    expect(text).toContain(`MOVE ${CANARY}77`);
    expect(text).toMatch(/MoneyWiz links it to a row with another amount\./);
    expect(text).toMatch(/MoneyWiz links this to Card .*Mar 3, 2026.*US\$190\.00.*PAY CANARY88/);
  });

  it("labels a MoneyWiz entry when there is no unique bank description", async () => {
    const line = { ...pair().lines[0], from_moneywiz: true, bank_description: null };
    server([pair({ lines: [line] })]);
    fireEvent.click(await tab());
    const cards = await screen.findByRole("list", { name: "Transfers to check" });
    expect(cards.textContent).toContain("No unique bank description matched this entry.");
    expect(cards.textContent).toContain(`MoneyWiz label · ${line.text}`);
    expect(cards.textContent).not.toContain("Bank description ·");
  });

  it("keeps an unlinked bank entry separate from a verified description", async () => {
    const line = {
      ...pair().lines[0],
      from_moneywiz: true,
      bank_description: null,
      possible_bank_entry: { day: "2026-03-03", text: "CANDIDATE CANARY" },
    };
    server([pair({ lines: [line] })]);
    fireEvent.click(await tab());
    const cards = await screen.findByRole("list", { name: "Transfers to check" });
    expect(cards.textContent).toContain("Possible bank entry · Mar 3, 2026");
    expect(cards.textContent).toContain("CANDIDATE CANARY");
    expect(cards.textContent).not.toContain("Bank description ·");
  });

  it("shows a confirmed investment gift separately even with no transfer questions", async () => {
    const gift = { day: "2026-05-13", account: "Test bank", currency: "CAD", cents: 31234 };
    server([], { transfers: async () => ({ pairs: [], gifts: [gift] }) });
    const list = await screen.findByRole("list", { name: "Gifts received for investing" });
    expect(list.textContent).toContain("May 13, 2026");
    expect(list.textContent).toContain("Test bank");
    expect(list.textContent).toContain("$312.34");
    expect(list.querySelector("button")).toBeNull();
    expect(screen.queryByRole("button", { name: /Transfers to check/ })).toBeNull();
  });

  it("opens the transfers group and marks the pair a status link names", async () => {
    window.location.hash = "#/fixcategories?group=transfers-to-check&pair=X%20%2F%20Y";
    try {
      server([pair(), pair({ key: "X / Y", a: "X", b: "Y", lines: [] })]);
      const cards = await screen.findByRole("list", { name: "Transfers to check" });
      const marked = cards.querySelectorAll('.transfer-card[aria-current="true"]');
      expect(marked).toHaveLength(1);
      expect(marked[0].textContent).toContain("X");
    } finally {
      window.location.hash = "";
    }
  });

  it("has no group when no pair is open or left", async () => {
    server([]);
    await table();
    await waitFor(() => expect(screen.queryByRole("button", { name: /Transfers to check/ })).toBeNull());
  });

  it("shows a loading state while the pairs are read", async () => {
    server([], { transfers: () => new Promise(() => undefined) });
    fireEvent.click(await tab());
    expect(await screen.findByText(/Reading your transfer groups/)).toBeTruthy();
  });

  it("says so when the pairs cannot be read, never 'no open pairs'", async () => {
    server([], { transfers: async () => ({ error: "disk gone", pairs: [] }) });
    fireEvent.click(await tab());
    expect((await screen.findByRole("alert")).textContent).toMatch(/Could not read the transfer groups: disk gone/);
    expect(screen.queryByText(/No transfer groups are open/)).toBeNull();
  });

  it("Keeping the group runs the registry action with a confirm, then the server's state offers Undo", async () => {
    const p = pair();
    const calls = server([p]);
    fireEvent.click(await tab());
    await expandOptions();
    fireEvent.click(await screen.findByRole("button", { name: `Keep this account group as is: ${p.key}` }));
    const undo = await screen.findByRole("button", { name: `Undo for group: ${p.key}` });
    expect(calls.run).toEqual([{ values: { action: "leave-transfer", pair: p.key }, confirm: true }]);
    expect(calls.stage).toHaveLength(0);
    expect(screen.getByRole("list", { name: "Transfers to check" }).textContent).toMatch(/MoneyWiz did not change/);
    fireEvent.click(undo);
    await expandOptions();
    await screen.findByRole("button", { name: `Keep this account group as is: ${p.key}` });
    expect(calls.run[1]).toEqual({ values: { action: "leave-transfer", pair: p.key, undo: true }, confirm: true });
  });

  it("after a reload a pair the owner left still shows, with Undo", async () => {
    const p = pair({ open: false, accepted: LEFT, ours: true });
    server([p]);
    fireEvent.click(await tab());
    expect(await screen.findByRole("button", { name: `Undo for group: ${p.key}` })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Keep this account group/ })).toBeNull();
  });

  it("a note the owner wrote by hand shows without an Undo", async () => {
    const p = pair({ open: false, accepted: "2026-01-01: my own reason", ours: false });
    server([p]);
    fireEvent.click(await tab());
    const cards = await screen.findByRole("list", { name: "Transfers to check" });
    expect(cards.textContent).toMatch(/your own note: 2026-01-01: my own reason/);
    expect(screen.queryByRole("button", { name: /Undo/ })).toBeNull();
  });

  it("a save the server does not keep is an error, never 'Saved'", async () => {
    const p = pair();
    server([p], {}, false);
    fireEvent.click(await tab());
    await expandOptions();
    fireEvent.click(await screen.findByRole("button", { name: `Keep this account group as is: ${p.key}` }));
    expect((await screen.findByRole("alert")).textContent).toMatch(/account group is still open/);
    expect(screen.queryByRole("button", { name: `Undo for group: ${p.key}` })).toBeNull();
    expect(screen.queryByText(/You kept this group/)).toBeNull();
  });

  it("shows the action's error and keeps the card open", async () => {
    const p = pair();
    server([p], { run: async () => ({ action: "moneywiz", argv: [], exit: 1, output: "cannot be left yet" }) });
    fireEvent.click(await tab());
    await expandOptions();
    fireEvent.click(await screen.findByRole("button", { name: `Keep this account group as is: ${p.key}` }));
    expect((await screen.findByRole("alert")).textContent).toMatch(/cannot be left yet/);
    expect(screen.queryByRole("button", { name: `Undo for group: ${p.key}` })).toBeNull();
  });

  it("while one save runs, every card's button is disabled and only its own shows busy", async () => {
    const a = pair();
    const b = pair({ key: "X / Y", a: "X", b: "Y" });
    let release: (r: ActionResult) => void = () => undefined;
    server([a, b], {
      run: () =>
        new Promise<ActionResult>((res) => {
          release = res;
        }),
    });
    fireEvent.click(await tab());
    await expandOptions();
    const first = await screen.findByRole("button", { name: `Keep this account group as is: ${a.key}` });
    const second = screen.getByRole("button", { name: `Keep this account group as is: ${b.key}` });
    fireEvent.click(first);
    await waitFor(() => expect(first.getAttribute("aria-busy")).toBe("true"));
    expect((second as HTMLButtonElement).disabled).toBe(true);
    expect(second.getAttribute("aria-busy")).toBeNull();
    release({ action: "moneywiz", argv: [], exit: 0, output: "ok" });
    await waitFor(() => expect((second as HTMLButtonElement).disabled).toBe(false));
  });

  it("two identical rows draw twice without a duplicate-key warning", async () => {
    const line = pair().lines[0];
    const spy = vi.spyOn(console, "error").mockImplementation(() => undefined);
    server([pair({ rows: 2, lines: [line, line] })]);
    fireEvent.click(await tab());
    const rows = await screen.findByRole("list", { name: /Rows of/ });
    expect(rows.querySelectorAll("li")).toHaveLength(2);
    expect(spy.mock.calls.some((c) => String(c[0]).includes("same key"))).toBe(false);
    spy.mockRestore();
  });
});

describe("the transfer pick makes a real link", () => {
  const story = (others: FixRow["story"] extends infer S ? (S extends { others: infer O } ? O : never) : never) => ({
    what: `Money came in to Acct ${CANARY}.`,
    others,
    no_other: null,
    before: [],
    before_counts: [],
    effects: [],
    usual: null,
  });
  const dep = (others: FixRow["matched"][]) =>
    row(7, {
      group: "uncategorized",
      category: "",
      category_kind: null,
      story: story(others.filter(Boolean) as never),
    });
  const one = (r: FixRow): FixRows => ({
    decisions: 1,
    groups: [grp("uncategorized", 1, "Rows with no category")],
    rows: [r],
  });
  const side = {
    day: "2026-03-08",
    account: `Bank ${CANARY}`,
    text: `X ${CANARY}`,
    cents: -7000,
    currency: "CAD",
    gid: "gSIDE",
    linkable: true,
    category: "Food",
  };

  it("offers the rows it can link with, and stages a link, never an accepted entry", async () => {
    const calls = setup({ load: async () => one(dep([side])) });
    await table();
    // One candidate: the primary button links it at once, and the category that goes is said first.
    expect(await screen.findByText(/That row's category \(Food\) goes/)).toBeTruthy();
    const link = screen.getByRole("button", { name: /^It is a transfer: link with Bank CANARY, Mar 8, 2026/ });
    expect(link.className).toMatch(/primary/);
    fireEvent.click(link);
    expect(counter()).toMatch(/1 done/);
    expect(
      screen.getByText(/MoneyWiz links the two rows when you apply\. Until then the row still counts\./),
    ).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() => expect(calls.stage.length).toBe(1));
    expect(calls.stage[0].edits[0].transfer_with).toBe(`Bank ${CANARY}`);
    expect(calls.stage[0].edits[0].other_gid).toBe("gSIDE");
    expect(calls.stage[0].accepted).toEqual([]);
  });

  it("with no equal and opposite row it says so and keeps the row open", async () => {
    setup({ load: async () => one(dep([{ ...side, linked: "Other" }])) });
    await table();
    fireEvent.click(screen.getByRole("button", { name: "It is a transfer" }));
    expect(await screen.findByText(/No equal and opposite row in your other accounts within 4 days/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Gift received for investing" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Sent to an untracked investment account" })).toBeNull();
    expect(counter()).toMatch(/1 left/);
    expect(counter()).toMatch(/0 done/);
  });

  it("keeps focus on the list after a pick, so the keys still work", async () => {
    setup({ load: async () => one(dep([])) });
    await table();
    const box = screen.getByRole("group", { name: "Fix rows" });
    fireEvent.click(screen.getByRole("button", { name: "Leave as is" }));
    await waitFor(() => expect(document.activeElement).toBe(box));
  });

  it("opens on all groups and lists the most one-click answers first", async () => {
    setup({
      load: async () => ({
        decisions: 3,
        groups: [grp("uncategorized", 1, "Rows with no category"), grp("refund-in-income", 2, "Refunds filed under")],
        rows: [
          row(1, { group: "uncategorized", category: "", category_kind: null }),
          row(2, { suggested: "A/B" }),
          row(3),
        ],
      }),
    });
    await table();
    const tabs = screen.getAllByRole("button").filter((b) => b.className.includes("fix-tab"));
    expect(tabs[0].textContent).toMatch(/^All groups/);
    expect(tabs[1].textContent).toMatch(/^Refunds/);
    expect(tabs[0].getAttribute("aria-pressed")).toBe("true");
  });

  it("says what the two account choices really do", async () => {
    setup({ load: async () => wide });
    await screen.findByRole("status", { name: "progress" });
    fireEvent.click(screen.getByRole("button", { name: /Accounts left out/ }));
    expect((await screen.findByText(/already count in earned and spent/)).textContent).toMatch(
      /"Stop asking, keep its rows" changes nothing in MoneyWiz/,
    );
  });
});

describe("the page leads with the conclusion and handles the writer's refusals", () => {
  const st = (over: Partial<NonNullable<FixRow["story"]>> = {}) => ({
    what: "",
    others: [],
    no_other: null,
    before: [],
    before_counts: [],
    effects: [],
    usual: null,
    ...over,
  });
  const one = (r: FixRow): FixRows => ({ decisions: 1, groups: [grp(r.group, 1, "G")], rows: [r] });
  const plain = (pk: number, over: Partial<FixRow> = {}) =>
    row(pk, { group: "uncategorized", category: "", category_kind: null, ...over });

  it("says what a cafe row probably is, with the count as proof", () => {
    const r = plain(1, {
      text: "CAFE DEMO",
      suggested: "Food/Coffee",
      story: st({
        before_counts: [
          { category: "Food/Coffee", count: 14 },
          { category: "Food/Other", count: 2 },
        ],
      }),
    });
    expect(headline(r)).toBe("Probably Food/Coffee: 14 of 16 earlier rows from CAFE DEMO are.");
  });

  it("says one move with both sides, and the month total in the home currency", () => {
    const side = {
      day: "2026-03-01",
      account: "Savings",
      text: "T",
      cents: -20000,
      currency: "CAD",
      linkable: true,
      gid: "x",
    };
    const mv = plain(1, { day: "2026-03-02", cents: 20000, story: st({ others: [side] }) });
    expect(headline(mv)).toBe(
      "Probably one move: $200.00 left Savings on Mar 1, 2026 and $200.00 came in here on Mar 2, 2026.",
    );
    const big = plain(2, {
      cents: -480000,
      currency: "USD",
      story: st({
        usual: { category: "Transport", period: "2026-12", total_cents: 960000, usual_cents: 40000, biggest: [] },
      }),
    });
    expect(headline(big, "USD")).toMatch(
      /Transport is US\$9,600\.00 in 2026-12; a usual month is US\$400\.00\. This row is US\$4,800\.00 of it\./,
    );
  });

  it("says plainly when it cannot tell, and shows the missing-data note only then", async () => {
    setup({
      load: async () =>
        one(
          plain(1, {
            story: st({
              no_other: "Savings has rows only up to Dec 3, 2026, so the other side may not be downloaded yet.",
            }),
          }),
        ),
    });
    const text = (await table()).textContent ?? "";
    expect(text).toMatch(/cashcast cannot tell what this is/);
    expect(text).toMatch(/may not be downloaded yet/);
  });

  it("undoes both rows of a linked pair", async () => {
    setup({ load: async () => wide });
    await screen.findByRole("status", { name: "progress" });
    fireEvent.click(screen.getByRole("button", { name: /Moves between accounts/ }));
    fireEvent.click(await screen.findByRole("button", { name: /Yes, one transfer: Acct A to Acct B/ }));
    expect(counter()).toMatch(/2 done/);
    fireEvent.click((await screen.findAllByRole("button", { name: "Undo pick" }))[0]);
    expect(counter()).toMatch(/0 done/);
  });

  it.each([0, 1])("keeps refused links open even when preview exits %i", async (exit) => {
    const side = {
      day: "2026-03-08",
      account: "Bank X",
      text: "X",
      cents: -7000,
      currency: "CAD",
      gid: "gS",
      linkable: true,
    };
    const r = plain(7, { story: st({ others: [side] }) });
    const calls = setup({
      load: async () => one(r),
      run: async () => ({
        action: "moneywiz",
        argv: [],
        exit,
        output: "row #1: no equal and opposite row in Bank X within 4 days yet: the row stays open",
      }),
    });
    await table();
    fireEvent.click(screen.getByRole("button", { name: /^It is a transfer: link with Bank X/ }));
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    expect(await screen.findByText(/Not linked: no equal and opposite row in Bank X/)).toBeTruthy();
    expect(counter()).toMatch(/1 left/);
    await waitFor(() => expect(calls.stage.at(-1)?.forget).toHaveLength(1));
    expect(calls.stage.at(-1)?.forget?.[0]).toMatchObject({ gid: r.gid });
    expect(calls.stage.at(-1)?.accepted).toEqual([]);
  });

  it("keeps focus on the list after an undo and after the last row", async () => {
    setup({ load: async () => one(plain(1)) });
    await table();
    const box = screen.getByRole("group", { name: "Fix rows" });
    fireEvent.click(screen.getByRole("button", { name: "Leave as is" }));
    await waitFor(() => expect(document.activeElement).toBe(box));
    (document.activeElement as HTMLElement).blur();
    fireEvent.click(screen.getByRole("button", { name: "Undo pick" }));
    await waitFor(() => expect(document.activeElement).toBe(box));
  });

  it("makes This is real the first answer only when the payee usually has the category", async () => {
    const usual = (cat: string) =>
      row(5, {
        group: "outlier-month",
        category: "Food",
        category_kind: 1,
        story: st({ before_counts: [{ category: cat, count: 4 }] }),
      });
    setup({ load: async () => one(usual("Food")) });
    await table();
    expect(screen.getByRole("button", { name: "This is real" }).className).toMatch(/primary/);
    expect(screen.getByRole("button", { name: "Pick a category" }).className).not.toMatch(/primary/);
    cleanup();
    setup({ load: async () => one(usual("Fun")) });
    await table();
    expect(screen.getByRole("button", { name: "This is real" }).className).not.toMatch(/primary/);
  });
});

describe("each transfer in an account group", () => {
  const line = (account: string, cents: number, other?: { account: string; cents: number }) => ({
    day: "2026-03-01",
    account,
    cents,
    currency: "CAD",
    text: `T ${CANARY}`,
    trace: null,
    linked: other ? { ...other, day: "2026-03-02", currency: "CAD", text: "L" } : null,
  });

  function show(p: TransferPair) {
    const leave = vi.fn();
    render(<TransferCards state={{ status: "ready", pairs: [p] }} busy="" onLeave={leave} onUndo={() => {}} />);
    const rows = within(screen.getByRole("list", { name: /Rows of/ })).getAllByRole("listitem");
    return { rows, leave };
  }

  it("shows an unrelated deposit and two withdrawals separately without netting them", () => {
    const p = pair({
      rows: 3,
      reason: "amounts differ by 165.00",
      gap_cents: 16500,
      lines: [line("Alpha", 20000), line("Beta", -2000), line("Beta", -1500)],
    });
    const { rows, leave } = show(p);
    expect(rows).toHaveLength(3);
    expect(rows[0].textContent).toMatch(/Deposit.*\$200\.00.*Alpha/);
    expect(rows[1].textContent).toMatch(/Withdrawal.*-\$20\.00.*Beta/);
    expect(rows[2].textContent).toMatch(/Withdrawal.*-\$15\.00.*Beta/);
    expect(document.body.textContent).not.toMatch(/165\.00|two sides|other half|↔/i);
    for (const row of rows) expect(within(row).queryByRole("button")).toBeNull();
    const more = screen.getByText("Options for all 3 transactions");
    expect(more.closest("details")?.open).toBe(false);
    fireEvent.click(more);
    expect(leave).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /Keep all 3 transactions/ }));
    expect(leave).toHaveBeenCalledWith(p);
  });

  it("flags a mismatched MoneyWiz link only for the affected transaction", () => {
    const { rows } = show(
      pair({
        rows: 2,
        lines: [
          line("Alpha", 20000, { account: "Beta", cents: -19000 }),
          line("Alpha", 10000, { account: "Beta", cents: -10000 }),
        ],
      }),
    );
    expect(rows[0].textContent).toMatch(/link may be wrong/i);
    expect(rows[0].textContent).toContain("-$190.00");
    expect(rows[1].textContent).not.toMatch(/link may be wrong/i);
    expect(document.body.textContent).not.toMatch(/\$300\.00|\$290\.00|differ by/);
  });

  it("preserves duplicate occurrences without adding their values or their linked sides", () => {
    const a = line("Alpha", 20000, { account: "Beta", cents: -19000 });
    const b = line("Beta", -19000, { account: "Alpha", cents: 20000 });
    b.day = "2026-03-02";
    if (b.linked) b.linked.day = a.day;
    const { rows } = show(pair({ gap_cents: 2000, rows: 4, lines: [a, a, b, b] }));
    expect(rows).toHaveLength(4);
    expect(document.body.textContent).not.toMatch(/\$400\.00|\$380\.00|\$20\.00/);
  });

  it("keeps currency conversion and incomplete link evidence distinct from a wrong amount", () => {
    const a = pair().lines[0];
    const { rows } = show(
      pair({
        rows: 2,
        lines: [
          { ...a, trace: null },
          { ...a, trace: null, linked: { account: "Beta", day: null, cents: null, currency: "", text: "" } },
        ],
      }),
    );
    expect(rows[0].textContent).toMatch(/different currencies/i);
    expect(rows[1].textContent).toMatch(/amount is unavailable/i);
    expect(document.body.textContent).not.toMatch(/link may be wrong|differ by/);
  });

  it("keeps an unverified transaction open when MoneyWiz evidence is missing", () => {
    const { rows } = show(pair({ reason: "no other half in any account", lines: [line("Savings", -500)] }));
    expect(rows[0].textContent).toMatch(/no verified match/i);
    expect(document.body.textContent).not.toMatch(/No account shows|other half/);
  });
});

describe("a probable move settles with one click", () => {
  const st = (over: Partial<NonNullable<FixRow["story"]>> = {}) => ({
    what: "",
    others: [],
    no_other: null,
    before: [],
    before_counts: [],
    effects: [],
    usual: null,
    ...over,
  });
  const outRow = (over: Partial<FixRow> = {}) =>
    row(21, {
      group: "own-move-candidate",
      category: "",
      category_kind: null,
      account: "Savings",
      cents: -20000,
      day: "2026-03-01",
      text: `OUT ${CANARY}`,
      ...over,
    });
  const inRow = (over: Partial<FixRow> = {}) =>
    row(22, {
      group: "own-move-candidate",
      category: "",
      category_kind: null,
      account: "Chequing",
      cents: 20000,
      day: "2026-03-02",
      text: `IN ${CANARY}`,
      ...over,
    });
  const both = (a: FixRow, b: FixRow): FixRows => ({
    decisions: 2,
    groups: [grp("own-move-candidate", 2, "Moves between accounts")],
    rows: [a, b],
  });
  const proof = "$200.00 left Savings on Mar 1, 2026 and came in to Chequing on Mar 2, 2026";

  it("settles both rows of an engine-proven pair with one pick, and does not offer a category", async () => {
    const a = outRow({ suggested: "transfer", why: proof, matched: partner(inRow()) });
    const b = inRow({ suggested: "transfer", why: proof, matched: partner(outRow()) });
    const calls = setup({ load: async () => both(a, b) });
    const t = await table();
    expect(t.textContent).toContain(`Probably one move: ${proof}.`);
    expect(t.textContent).not.toMatch(/Use transfer/);
    expect(screen.getAllByRole("button", { name: /^It is a transfer: link with/ })[0].className).toMatch(/primary/);
    fireEvent.click(screen.getAllByRole("button", { name: /^It is a transfer: link with/ })[0]);
    expect(counter()).toMatch(/2 done/);
    expect(counter()).toMatch(/0 left/);
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() => expect(calls.stage.length).toBe(1));
    expect(calls.stage[0].edits).toHaveLength(1);
    expect(calls.stage[0].accepted).toEqual([]);
  });

  it("accepts the proven pair with Enter, and undo of one row reopens both", async () => {
    const a = outRow({ suggested: "transfer", why: proof, matched: partner(inRow()) });
    const b = inRow({ suggested: "transfer", why: proof, matched: partner(outRow()) });
    setup({ load: async () => both(a, b) });
    await table();
    fireEvent.keyDown(screen.getByRole("group", { name: "Fix rows" }), { key: "Enter" });
    expect(counter()).toMatch(/2 done/);
    fireEvent.click(screen.getAllByRole("button", { name: "Undo pick" })[0]);
    expect(counter()).toMatch(/0 done/);
  });

  it("does not repeat the other side under a headline that already names it", async () => {
    const a = outRow({
      story: st({ others: [{ ...partner(inRow()), text: "UNIQUEOTHERTEXT" }] }),
    });
    setup({ load: async () => ({ decisions: 1, groups: [grp("own-move-candidate", 1, "Moves")], rows: [a] }) });
    const t = (await table()).textContent ?? "";
    expect(t).toMatch(/Probably one move/);
    expect(t).not.toMatch(/The other side:/);
  });

  it("keeps one answer for an outlier that is real, and says the proof once on a category row", async () => {
    const o = row(5, {
      group: "outlier-month",
      category: "Food",
      category_kind: 1,
      story: st({ before_counts: [{ category: "Food", count: 4 }] }),
    });
    setup({ load: async () => ({ decisions: 1, groups: [grp("outlier-month", 1, "Months")], rows: [o] }) });
    await table();
    expect(screen.getByRole("button", { name: "This is real" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Leave as is" })).toBeNull();
    cleanup();
    const c = row(6, {
      group: "uncategorized",
      category: "",
      category_kind: null,
      suggested: "Food/Coffee",
      why: "14 of 16 earlier rows from CAFE are Food/Coffee",
      story: st({
        before_counts: [
          { category: "Food/Coffee", count: 14 },
          { category: "Food/Other", count: 2 },
        ],
      }),
    });
    setup({ load: async () => ({ decisions: 1, groups: [grp("uncategorized", 1, "No category")], rows: [c] }) });
    const text = (await table()).textContent ?? "";
    expect(text.match(/14 of 16 earlier rows/g)).toHaveLength(1);
  });
});

function partner(r: FixRow) {
  return {
    day: r.day,
    account: r.account,
    text: r.text,
    cents: r.cents,
    currency: r.currency,
    gid: r.gid,
    linkable: true,
    category: "",
  };
}

describe("linking over a pick, and refusals that are not links", () => {
  const st = (others: FixMatch[] = []) => ({
    what: "",
    others,
    no_other: null,
    before: [],
    before_counts: [],
    effects: [],
    usual: null,
  });
  const a = () =>
    row(31, {
      group: "uncategorized",
      category: "",
      category_kind: null,
      account: "Savings",
      cents: -20000,
      day: "2026-03-01",
      text: `OUT ${CANARY}`,
      story: st([partner(b0())]),
    });
  const b0 = () =>
    row(32, {
      group: "uncategorized",
      category: "",
      category_kind: null,
      account: "Chequing",
      cents: 20000,
      day: "2026-03-02",
      text: `IN ${CANARY}`,
    });
  const b = () => ({ ...b0(), story: st([partner(a())]) });
  const view = (): FixRows => ({
    decisions: 2,
    groups: [grp("uncategorized", 2, "No category")],
    rows: [a(), b()],
  });

  it("replaces the partner's own pick, says so, and gives it back on undo", async () => {
    const calls = setup({ load: async () => view() });
    await table();
    // Row B (second in the list, older) is left as is first.
    fireEvent.click(screen.getAllByRole("button", { name: "Leave as is" })[0]);
    expect(counter()).toMatch(/1 done/);
    fireEvent.click(screen.getByRole("button", { name: /^It is a transfer: link with Chequing/ }));
    expect(counter()).toMatch(/2 done/);
    expect(screen.getByText(/This replaces your pick for that row/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() => expect(calls.stage.length).toBe(1));
    expect(calls.stage[0].edits).toHaveLength(1);
    expect(calls.stage[0].accepted).toEqual([]);
    fireEvent.click(screen.getAllByRole("button", { name: "Undo pick" })[0]);
    expect(counter()).toMatch(/1 done/);
    expect(screen.getByText("leave as is")).toBeTruthy();
  });

  it("restores a partner's earlier choice after a refused link", async () => {
    setup({
      load: async () => view(),
      run: async () => ({ action: "moneywiz", argv: [], exit: 0, output: "row #1: excluded account" }),
    });
    await table();
    fireEvent.click(screen.getAllByRole("button", { name: "Leave as is" })[0]);
    fireEvent.click(screen.getByRole("button", { name: /^It is a transfer: link with Chequing/ }));
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await screen.findByText(/Not linked: excluded account/);
    expect(counter()).toMatch(/1 done/);
    expect(screen.getByText("leave as is")).toBeTruthy();
  });

  it("shows a refused category pick at its row and keeps the row open", async () => {
    const r = row(40, { group: "uncategorized", category: "", category_kind: null, suggested: "Food/Coffee" });
    const calls = setup({
      load: async () => ({ decisions: 1, groups: [grp("uncategorized", 1, "No category")], rows: [r] }),
      run: async () => ({
        action: "moneywiz",
        argv: [],
        exit: 1,
        output: "row #1: the row changed in MoneyWiz since the check",
      }),
    });
    await table();
    fireEvent.click(screen.getByRole("button", { name: "Use Food/Coffee" }));
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    expect(await screen.findByText(/Not changed: the row changed in MoneyWiz since the check/)).toBeTruthy();
    expect(counter()).toMatch(/1 left/);
    await waitFor(() => expect(calls.stage.at(-1)?.forget).toHaveLength(1));
  });

  it("says so when a refusal names a row that is not in this batch", async () => {
    const r = row(41, { group: "uncategorized", category: "", category_kind: null, suggested: "Food/Coffee" });
    setup({
      load: async () => ({ decisions: 1, groups: [grp("uncategorized", 1, "No category")], rows: [r] }),
      stage: async () => ({ edits: 3, remembered: 0 }),
      run: async () => ({ action: "moneywiz", argv: [], exit: 1, output: "row #1: an earlier pick was refused" }),
    });
    await table();
    fireEvent.click(screen.getByRole("button", { name: "Use Food/Coffee" }));
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    expect(await screen.findByText(/an earlier pick was refused/)).toBeTruthy();
  });

  it("says when the row's own category goes, before the pick", async () => {
    const o = row(42, {
      group: "refund-in-income",
      category: "Salary",
      category_kind: 2,
      story: st([partner(b0())]),
    });
    setup({ load: async () => ({ decisions: 1, groups: [grp("refund-in-income", 1, "Refunds")], rows: [o] }) });
    const t = (await table()).textContent ?? "";
    expect(t).toMatch(/This row's category \(Salary\) goes too/);
  });
});

describe("Link on a pair card", () => {
  const join = (over: Partial<NonNullable<TransferPair["lines"][0]["join"]>> = {}) => ({
    gid: "gL1",
    account: `Bank ${CANARY}`,
    day: "2026-03-01",
    cents: 20000,
    text: `MOVE ${CANARY}77`,
    category: "",
    with: `Card ${CANARY}`,
    other_gid: "gL2",
    other_day: "2026-03-03",
    other_cents: -20000,
    other_text: `PAY ${CANARY}88`,
    other_category: "",
    ...over,
  });
  const offered = (j = join()) => {
    const p = pair();
    return pair({ lines: [{ ...p.lines[0], linked: null, trace: null, candidates: 1, join: j }] });
  };
  const open = async () => {
    fireEvent.click(await screen.findByRole("button", { name: /Transfers to check/ }));
    await screen.findByRole("list", { name: "Transfers to check" });
  };

  it("offers one Link button that names both rows, only when exactly one row can join", async () => {
    setup({ transfers: async () => ({ pairs: [offered()] }) });
    await open();
    const card = screen.getByRole("list", { name: "Transfers to check" });
    expect(card.textContent).toMatch(/Possible match.*Mar 3, 2026, Card .*PAY CANARY88/);
    expect(screen.getAllByRole("button", { name: /^Link rows:/ })).toHaveLength(1);
  });

  it("says several candidates exist and offers no link", async () => {
    const p = pair();
    setup({
      transfers: async () => ({
        pairs: [pair({ lines: [{ ...p.lines[0], linked: null, trace: null, candidates: 3, join: null }] })],
      }),
    });
    await open();
    expect(screen.queryByRole("button", { name: /^Link rows:/ })).toBeNull();
    expect(screen.getByRole("list", { name: "Transfers to check" }).textContent).toMatch(/3 rows could join/);
    expect(document.body.textContent).not.toContain("Pick the right one in MoneyWiz");
  });

  it("stages the exact link in the batch, warns when a category goes, and undo takes it out", async () => {
    const calls = setup({
      transfers: async () => ({ pairs: [offered(join({ category: "Salary", other_category: "Gifts" }))] }),
    });
    await open();
    fireEvent.click(screen.getByRole("button", { name: /^Link rows:/ }));
    const text = screen.getByRole("list", { name: "Transfers to check" }).textContent ?? "";
    expect(text).toMatch(/This row's category \(Salary\) goes too/);
    expect(text).toMatch(/That row's category \(Gifts\) goes/);
    expect(screen.queryByText("Options for this account group")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() => expect(calls.stage.length).toBeGreaterThan(0));
    expect(calls.stage[0].edits).toEqual([
      {
        gid: "gL1",
        account: `Bank ${CANARY}`,
        day: "2026-03-01",
        cents: 20000,
        text: `MOVE ${CANARY}77`,
        category: "",
        transfer_with: `Card ${CANARY}`,
        other_gid: "gL2",
      },
    ]);
    fireEvent.click(screen.getByRole("button", { name: /^Undo link:/ }));
    expect(screen.getByRole("button", { name: /^Link rows:/ })).toBeTruthy();
  });

  it("shows the writer's refusal at the card line and forgets the pick", async () => {
    const calls = setup({
      transfers: async () => ({ pairs: [offered()] }),
      stage: async (_u, req) => {
        calls_.push(req);
        return { edits: req.edits.length, remembered: 0 };
      },
      run: async (_u, _n, v) =>
        v.dry_run
          ? { action: "moneywiz", argv: [], exit: 1, output: "row #1: the other row moved on" }
          : { action: "moneywiz", argv: [], exit: 0, output: "ok" },
    });
    void calls;
    await open();
    fireEvent.click(screen.getByRole("button", { name: /^Link rows:/ }));
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() =>
      expect(screen.getByRole("list", { name: "Transfers to check" }).textContent).toMatch(
        /Not linked: the other row moved on/,
      ),
    );
    expect(calls_.at(-1)?.forget).toEqual([
      { gid: "gL1", account: `Bank ${CANARY}`, day: "2026-03-01", cents: 20000, text: `MOVE ${CANARY}77` },
    ]);
    expect(screen.getByRole("button", { name: /^Link rows:/ })).toBeTruthy();
  });
});
const calls_: FixStageRequest[] = [];

describe("the category picker order", () => {
  const kinds = (list: [string, "income" | "expense"][]) =>
    ({
      tree: "",
      categories: list.map(([path, kind]) => ({ path, kind })),
      missing: [],
      suggestions: [],
      applied: 0,
      lastApplied: null,
      pending: [],
    }) as unknown as MoneyWizCategories;
  const options = () =>
    within(screen.getByRole("list", { name: "Matching categories" }))
      .getAllByRole("button")
      .map((b) => b.textContent);

  it("reuses existing names and stages a new child with its parent type", async () => {
    const calls = setup({
      categories: async () =>
        kinds([
          ["CANARY", "expense"],
          ["CANARY/Old name", "expense"],
        ]),
    });
    await table();
    fireEvent.keyDown(screen.getByRole("group", { name: "Fix rows" }), { key: "c" });
    fireEvent.click(await screen.findByRole("button", { name: "New category" }));
    fireEvent.change(screen.getByLabelText("Parent category"), { target: { value: "CANARY" } });
    const name = screen.getByLabelText("New category name");
    fireEvent.change(name, { target: { value: " old  NAME " } });
    expect(screen.getByRole("button", { name: "Use CANARY/Old name" })).toBeTruthy();
    fireEvent.change(name, { target: { value: " New child " } });
    fireEvent.click(screen.getByRole("button", { name: "Create and select" }));
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() =>
      expect(calls.stage[0].edits[0]).toMatchObject({
        category: "CANARY/New child",
        category_kind: "expense",
        create_category: true,
      }),
    );
    expect(await screen.findByRole("button", { name: "Back up and apply" })).toBeTruthy();
    expect(calls.run.every((c) => !c.confirm)).toBe(true);
  });

  it("offers the proposed path for a single row and stages it only after a pick", async () => {
    const calls = setup({
      load: async () => ({ ...data, rows: [row(1, { cents: -998, proposed_path: "CANARY/Child" })] }),
      categories: async () => kinds([["CANARY", "expense"]]),
    });
    const button = await screen.findByRole("button", { name: "Add this category to my review" });
    expect(calls.stage).toHaveLength(0);
    fireEvent.click(button);
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() =>
      expect(calls.stage[0].edits[0]).toMatchObject({ category: "CANARY/Child", create_category: true }),
    );
  });

  it("distinguishes shared paths and stages the owner's chosen kind", async () => {
    const calls = setup({
      categories: async () =>
        kinds([
          ["CANARY", "expense"],
          ["CANARY", "income"],
        ]),
    });
    await table();
    fireEvent.keyDown(screen.getByRole("group", { name: "Fix rows" }), { key: "c" });
    await screen.findByRole("combobox", { name: "Category" });
    expect(options().sort()).toEqual(["CANARY · expense", "CANARY · income"]);
    fireEvent.click(screen.getByRole("button", { name: "CANARY · expense" }));
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() =>
      expect(calls.stage[0].edits[0]).toMatchObject({ category: "CANARY", category_kind: "expense" }),
    );
  });

  it("offers the right kind first: income for money in, expense for money out", async () => {
    setup({
      categories: async () =>
        kinds([
          ["Food/Groceries", "expense"],
          ["Food/Coffee", "expense"],
          ["Salary", "income"],
          ["Refund", "income"],
        ]),
      load: async () => ({ ...data, rows: [row(1, { cents: 250000 }), row(2, { cents: -4000 })] }),
    });
    await table();
    const box = screen.getByRole("group", { name: "Fix rows" });
    fireEvent.keyDown(box, { key: "ArrowDown" });
    fireEvent.keyDown(box, { key: "c" });
    await screen.findByRole("combobox", { name: "Category" });
    const first = options();
    // Money in: income categories lead, under their own header.
    expect(first.slice(0, 2).sort()).toEqual(["Refund", "Salary"]);
    expect(screen.getByRole("list", { name: "Matching categories" }).textContent).toMatch(/Likely for/);
  });

  it("keeps plain filtering once the owner types", async () => {
    setup({
      categories: async () =>
        kinds([
          ["Food/Groceries", "expense"],
          ["Salary", "income"],
        ]),
      load: async () => ({ ...data, rows: [row(1, { cents: 250000 })] }),
    });
    await table();
    const box = screen.getByRole("group", { name: "Fix rows" });
    fireEvent.keyDown(box, { key: "ArrowDown" });
    fireEvent.keyDown(box, { key: "c" });
    const input = (await screen.findByRole("combobox", { name: "Category" })) as HTMLInputElement;
    fireEvent.change(input, { target: { value: "groc" } });
    expect(options()).toEqual(["Food/Groceries"]);
  });
});

describe("Review one by one", () => {
  const start = async () => {
    const calls = setup();
    await table();
    fireEvent.click(screen.getByRole("button", { name: /Refunds/ }));
    fireEvent.click(screen.getByRole("button", { name: "Review one by one" }));
    return calls;
  };
  const keys = () => screen.getByRole("group", { name: "Fix rows" });
  const where = () => screen.getByRole("status", { name: "review position" }).textContent;
  const shownRows = () => within(screen.getByRole("table", { name: "Rows to fix" })).getAllByRole("row").length - 1;

  it("shows one row at a time with a counter, and the whole list again on demand", async () => {
    await start();
    expect(shownRows()).toBe(1);
    expect(where()).toBe("1 of 2");
    fireEvent.click(screen.getByRole("button", { name: "See all rows" }));
    expect(shownRows()).toBe(2);
    expect(screen.queryByRole("status", { name: "review position" })).toBeNull();
  });

  it("Enter takes the suggestion and moves on; skip and back walk without deciding", async () => {
    await start();
    fireEvent.keyDown(keys(), { key: "s" });
    expect(where()).toBe("2 of 2 · Last row");
    expect(counter()).toMatch(/0 done/);
    fireEvent.keyDown(keys(), { key: "s" });
    expect(where()).toBe("2 of 2 · Last row");
    fireEvent.keyDown(keys(), { key: "b" });
    expect(where()).toBe("1 of 2");
    fireEvent.keyDown(keys(), { key: "b" });
    expect(where()).toBe("1 of 2");
    fireEvent.keyDown(keys(), { key: "Enter" });
    expect(counter()).toMatch(/1 done/);
    expect(where()).toBe("2 of 2 · Last row");
  });

  it("has Skip and Back buttons that do the same", async () => {
    await start();
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    expect(where()).toBe("2 of 2 · Last row");
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(where()).toBe("1 of 2");
  });

  it("says when every row of the group has an answer", async () => {
    await start();
    fireEvent.keyDown(keys(), { key: "Enter" });
    fireEvent.keyDown(keys(), { key: "l" });
    expect((await screen.findByRole("status", { name: "review done" })).textContent).toMatch(
      /Every row here has an answer/,
    );
    expect(counter()).toMatch(/2 done/);
  });
});

describe("picks kept across a reload", () => {
  const KEEP = "cashcast-fix-picks:alex";
  beforeEach(() => localStorage.clear());

  it("saves a pick on this computer as soon as it is made", async () => {
    setup();
    await table();
    fireEvent.click(screen.getByRole("button", { name: /Refunds/ }));
    fireEvent.keyDown(screen.getByRole("group", { name: "Fix rows" }), { key: "Enter" });
    await waitFor(() => expect(JSON.parse(localStorage.getItem(KEEP) ?? "[]")).toHaveLength(1));
    expect(localStorage.getItem(KEEP)).not.toContain(CANARY);
  });

  it("brings the picks back after a reload and says how many", async () => {
    const first = setup();
    await table();
    fireEvent.click(screen.getByRole("button", { name: /Refunds/ }));
    fireEvent.keyDown(screen.getByRole("group", { name: "Fix rows" }), { key: "Enter" });
    await waitFor(() => expect(localStorage.getItem(KEEP)).not.toBeNull());
    cleanup();
    void first;
    setup();
    await table();
    expect(counter()).toMatch(/1 done/);
    expect(screen.getByRole("status", { name: "kept picks" }).textContent).toMatch(
      /Restored 1 pick from your last visit/,
    );
  });

  it("drops a pick whose row changed and says so", async () => {
    setup();
    await table();
    fireEvent.click(screen.getByRole("button", { name: /Refunds/ }));
    fireEvent.keyDown(screen.getByRole("group", { name: "Fix rows" }), { key: "Enter" });
    await waitFor(() => expect(localStorage.getItem(KEEP)).not.toBeNull());
    cleanup();
    setup({
      load: async () => ({ ...data, rows: rows.map((r) => (r.pk === 1 ? { ...r, cents: 99999 } : r)) }),
    });
    await table();
    expect(counter()).toMatch(/0 done/);
    expect(screen.getByRole("status", { name: "kept picks" }).textContent).toMatch(
      /1 pick dropped because the row changed or left the list/,
    );
  });

  it("forgets the picks once they are applied", async () => {
    setup();
    await table();
    fireEvent.click(screen.getByRole("button", { name: /Refunds/ }));
    fireEvent.keyDown(screen.getByRole("group", { name: "Fix rows" }), { key: "Enter" });
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await screen.findByLabelText("preview");
    fireEvent.click(screen.getByRole("button", { name: "Back up and apply" }));
    await waitFor(() => expect(localStorage.getItem(KEEP)).toBeNull());
  });
});

describe("picks stay with the person who made them", () => {
  it("never writes one person's picks under another when the person changes in place", async () => {
    const api: FixCategoriesApi = {
      load: async () => data,
      categories: async () => cats,
      transfers: async () => ({ pairs: [] }),
      stage: async () => ({ edits: 0, remembered: 0 }),
      run: async () => ({ action: "moneywiz", argv: [], exit: 0, output: "ok" }),
    };
    const { rerender } = render(<FixCategories user="alex" api={api} />);
    await table();
    fireEvent.click(screen.getByRole("button", { name: /Refunds/ }));
    fireEvent.keyDown(screen.getByRole("group", { name: "Fix rows" }), { key: "Enter" });
    await waitFor(() => expect(localStorage.getItem("cashcast-fix-picks:alex")).not.toBeNull());
    rerender(<FixCategories user="sam" api={api} />);
    await table();
    await waitFor(() => expect(counter()).toMatch(/0 done/));
    expect(localStorage.getItem("cashcast-fix-picks:sam")).toBeNull();
    expect(JSON.parse(localStorage.getItem("cashcast-fix-picks:alex") ?? "[]")).toHaveLength(1);
  });
});

describe("small review details", () => {
  it("says 'Use the 1 suggestion' in the singular", async () => {
    setup({ load: async () => ({ ...data, rows: [row(21, { suggested: "A/B" }), row(23)] }) });
    fireEvent.click(await screen.findByRole("button", { name: "Accept all 1 suggestion" }));
    expect(screen.getByRole("button", { name: "Use the 1 suggestion" })).toBeTruthy();
  });

  it("says 'Last row' when a skip cannot go further", async () => {
    setup();
    await table();
    fireEvent.click(screen.getByRole("button", { name: /Refunds/ }));
    fireEvent.click(screen.getByRole("button", { name: "Review one by one" }));
    const keys = screen.getByRole("group", { name: "Fix rows" });
    fireEvent.keyDown(keys, { key: "s" });
    fireEvent.keyDown(keys, { key: "s" });
    expect(screen.getByRole("status", { name: "review position" }).textContent).toMatch(/2 of 2 · Last row/);
  });
});

const saved = (over: Partial<FixSettled> = {}): FixSettled => ({
  gid: "gS1",
  day: "2026-02-01",
  account: `Acct ${CANARY}`,
  text: `Old ${CANARY}`,
  cents: -5000,
  currency: "CAD",
  group: "outlier-row",
  decided: "2026-10-01",
  reason: "this is real",
  ...over,
});

describe("Your decisions", () => {
  it("lists each saved decision with its reason, in plain words and without any id", async () => {
    setup({
      load: async () => ({
        ...data,
        settled: [saved(), saved({ gid: "gS2", text: `Other ${CANARY}`, reason: "leave as is" })],
      }),
    });
    await table();
    const panel = screen.getByRole("group", { name: "Your decisions" });
    expect(panel.textContent).toMatch(/Your decisions \(2\)/);
    expect(panel.textContent).toContain(`Old ${CANARY}`);
    expect(panel.textContent).toMatch(/this is real/);
    expect(panel.textContent).toMatch(/leave as is/);
    expect(panel.textContent).not.toMatch(/gS1|gS2/);
  });

  it("shows no panel when nothing is saved", async () => {
    setup();
    await table();
    expect(screen.queryByRole("group", { name: "Your decisions" })).toBeNull();
  });

  it("asks first, then forgets the decision, reloads, and shows a loading state on the button", async () => {
    let reads = 0;
    const staged: FixStageRequest[] = [];
    let release: () => void = () => {};
    setup({
      load: async () => {
        reads += 1;
        return { ...data, settled: reads === 1 ? [saved()] : [] };
      },
      stage: async (_u, req) => {
        staged.push(req);
        await new Promise<void>((r) => {
          release = r;
        });
        return { edits: 0, remembered: 0, reopened: 1 };
      },
    });
    await table();
    fireEvent.click(screen.getByRole("button", { name: `Forget decision: Old ${CANARY}` }));
    expect(staged).toHaveLength(0);
    const ask = screen.getByRole("group", { name: "confirm forget" });
    expect(ask.textContent).toMatch(/will ask about this row again/);
    fireEvent.click(within(ask).getByRole("button", { name: "Forget it" }));
    await waitFor(() => expect(staged).toHaveLength(1));
    expect(staged[0]).toMatchObject({ edits: [], accepted: [], reopen: ["gS1"] });
    expect(within(ask).getByRole("button", { name: "Forget it" }).getAttribute("aria-busy")).toBe("true");
    release();
    await waitFor(() => expect(screen.queryByRole("group", { name: "Your decisions" })).toBeNull());
    expect(reads).toBe(2);
  });

  it("cancel keeps the decision, and a failed forget says why and keeps it", async () => {
    setup({
      load: async () => ({ ...data, settled: [saved()] }),
      stage: async () => {
        throw new Error("cashcast.toml is not writable");
      },
    });
    await table();
    fireEvent.click(screen.getByRole("button", { name: `Forget decision: Old ${CANARY}` }));
    fireEvent.click(
      within(screen.getByRole("group", { name: "confirm forget" })).getByRole("button", { name: "Cancel" }),
    );
    expect(screen.queryByRole("group", { name: "confirm forget" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: `Forget decision: Old ${CANARY}` }));
    fireEvent.click(
      within(screen.getByRole("group", { name: "confirm forget" })).getByRole("button", { name: "Forget it" }),
    );
    expect((await screen.findByRole("alert")).textContent).toMatch(/cashcast\.toml is not writable/);
    expect(screen.getByRole("group", { name: "Your decisions" })).toBeTruthy();
  });
});

describe("Your decisions at real size", () => {
  const many = (n: number) =>
    Array.from({ length: n }, (_, i) =>
      saved({
        gid: `gM${i}`,
        text: `Row ${i} ${CANARY}`,
        decided: `2026-10-${String((i % 28) + 1).padStart(2, "0")}`,
      }),
    );

  it("starts closed, counts all decisions in its title, shows newest first and 20 at a time", async () => {
    setup({ load: async () => ({ ...data, settled: many(45) }) });
    await table();
    const panel = screen.getByRole("group", { name: "Your decisions" });
    expect(panel.querySelector("details")?.hasAttribute("open")).toBe(false);
    expect(panel.textContent).toMatch(/Your decisions \(45\)/);
    expect(panel.querySelectorAll("li")).toHaveLength(20);
    // newest decision first: day 28 of the month is the newest
    expect(panel.querySelector("li")?.textContent).toMatch(/decided .*28/);
    fireEvent.click(within(panel).getByRole("button", { name: /Show more \(25 left\)/ }));
    expect(panel.querySelectorAll("li")).toHaveLength(40);
    fireEvent.click(within(panel).getByRole("button", { name: /Show more \(5 left\)/ }));
    expect(panel.querySelectorAll("li")).toHaveLength(45);
    expect(within(panel).queryByRole("button", { name: /Show more/ })).toBeNull();
  });

  it("one search box narrows the list and says when nothing matches", async () => {
    setup({ load: async () => ({ ...data, settled: many(30) }) });
    await table();
    const panel = screen.getByRole("group", { name: "Your decisions" });
    const box = within(panel).getByLabelText(/Search your decisions/);
    fireEvent.change(box, { target: { value: "row 7 " } });
    expect(panel.querySelectorAll("li")).toHaveLength(1);
    fireEvent.change(box, { target: { value: "no such thing" } });
    expect(panel.textContent).toMatch(/No decision matches that search/);
    expect(panel.querySelectorAll("li")).toHaveLength(0);
  });

  it("says how many decisions are for rows that no longer exist, even when nothing else is listed", async () => {
    setup({ load: async () => ({ ...data, settled: [], decided_missing: 3 }) });
    await table();
    const panel = screen.getByRole("group", { name: "Your decisions" });
    expect(panel.textContent).toMatch(/3 decisions are for rows that no longer exist/);
  });

  it("lists decided accounts with the same Forget, which takes the account decision back", async () => {
    const staged: FixStageRequest[] = [];
    setup({
      load: async () => ({
        ...data,
        settled: [],
        decided_accounts: [
          {
            account: `Old card ${CANARY}`,
            how: "removed from totals",
            decided: "2026-10-03",
            reason: "remove from totals",
          },
        ],
      }),
      stage: async (_u, req) => {
        staged.push(req);
        return { edits: 0, remembered: 0, reopened: 1 };
      },
    });
    await table();
    const panel = screen.getByRole("group", { name: "Your decisions" });
    expect(panel.textContent).toMatch(/Your decisions \(1\)/);
    expect(panel.textContent).toMatch(/removed from totals/);
    fireEvent.click(within(panel).getByRole("button", { name: `Forget decision: Old card ${CANARY}` }));
    const ask = screen.getByRole("group", { name: "confirm forget" });
    expect(ask.textContent).toMatch(/its rows count again/);
    fireEvent.click(within(ask).getByRole("button", { name: "Forget it" }));
    await waitFor(() => expect(staged).toHaveLength(1));
    expect(staged[0]).toMatchObject({ reopen_accounts: [`Old card ${CANARY}`] });
  });
});

describe("Settled by the rules", () => {
  it("shows one short line per explained group with its count and reason", async () => {
    setup({
      load: async () => ({
        ...data,
        groups: [
          ...data.groups,
          {
            word: "own-move",
            title: "Moves between your accounts",
            count: 12,
            status: "explained",
            note: "The bank files show both halves.",
          },
        ],
      }),
    });
    await table();
    const box = screen.getByRole("group", { name: "Settled by the rules" });
    expect(box.textContent).toMatch(/Moves between your accounts: 12 rows\. The bank files show both halves\./);
    expect(screen.queryByText(/Undo/, { selector: "summary" })).toBeNull();
  });
});

describe("Remove from totals", () => {
  const withAccounts = { ...wide };
  const open = () => fireEvent.click(screen.getByRole("button", { name: /Accounts/ }));

  it("asks first with the number of rows that leave, and saves it as its own decision", async () => {
    const calls = setup({
      load: async () => withAccounts,
      stage: async (_u, req) => {
        calls.stage.push(req);
        return { edits: 0, remembered: req.not_tracked?.length ?? 0 };
      },
    });
    await screen.findByRole("status", { name: "progress" });
    open();
    const t = await screen.findByRole("table", { name: "Accounts left out of net worth" });
    fireEvent.click(within(t).getByRole("button", { name: /Remove from totals \(3 rows\)/ }));
    const ask = screen.getByRole("group", { name: "confirm remove" });
    expect(ask.textContent).toMatch(/Bank CANARY/);
    expect(ask.textContent).toMatch(/3 rows stop counting in earned and spent/);
    fireEvent.click(within(ask).getByRole("button", { name: "Yes, remove it" }));
    expect(within(t).getByText(/Removed from totals \(3 rows\)/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    fireEvent.click(await screen.findByRole("button", { name: "Save decisions" }));
    await waitFor(() => expect(calls.stage.length).toBeGreaterThan(0));
    const last = calls.stage.at(-1) as FixStageRequest;
    expect(last.not_tracked).toEqual([{ account: "Bank CANARY", reason: "remove from totals" }]);
    expect(last.accepted_accounts ?? []).toEqual([]);
  });

  it("keeps 'Stop asking, keep its rows' as a different choice and never calls it leaving the account out", async () => {
    setup({ load: async () => withAccounts });
    await screen.findByRole("status", { name: "progress" });
    open();
    const t = await screen.findByRole("table", { name: "Accounts left out of net worth" });
    expect(within(t).getAllByRole("button", { name: /Stop asking, keep its rows/ }).length).toBeGreaterThan(0);
    expect(document.body.textContent).not.toMatch(/leave it out/i);
  });

  it("cancel changes nothing", async () => {
    setup({ load: async () => withAccounts });
    await screen.findByRole("status", { name: "progress" });
    open();
    const t = await screen.findByRole("table", { name: "Accounts left out of net worth" });
    fireEvent.click(within(t).getAllByRole("button", { name: /Remove from totals/ })[0]);
    fireEvent.click(
      within(screen.getByRole("group", { name: "confirm remove" })).getByRole("button", { name: "Cancel" }),
    );
    expect(counter()).toMatch(/0 done/);
  });
});

describe("a same-amount row that is already linked elsewhere", () => {
  const linked: FixRow = row(9, {
    text: "moneymovement transfer",
    cents: 45600,
    category: "",
    group: "uncategorized",
    story: {
      what: "",
      others: [
        {
          day: "2026-03-09",
          account: `Bravo ${CANARY}`,
          text: `Out ${CANARY}`,
          cents: -45600,
          currency: "CAD",
          linked: `Charlie ${CANARY}`,
          gid: "o1",
          linkable: false,
        },
      ],
      no_other: null,
      before: [],
      before_counts: [],
      effects: [],
      usual: null,
    },
  });
  it("is named in the headline, never 'no matching row'", () => {
    expect(headline(linked)).not.toMatch(/no matching row/);
    expect(headline(linked)).toContain(`Charlie ${CANARY}`);
  });
});
