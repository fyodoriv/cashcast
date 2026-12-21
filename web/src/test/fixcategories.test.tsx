import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import type { ActionResult, FixRow, FixRows, FixStageRequest, MoneyWizCategories } from "../types";
import { FixCategories, type FixCategoriesApi, monthBuckets, pairMoves, summarize } from "../views/FixCategories";
import fixture from "./fixture.json";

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
  row(2, { text: `Other ${CANARY}` }),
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
    expect(within(t).getAllByRole("row")).toHaveLength(1 + 2);
    expect(screen.getByRole("button", { name: /Refunds filed under an income category/ }).textContent).toMatch(/2/);
    expect(counter()).toMatch(/4 left/);
    expect(counter()).toMatch(/0 done/);
    fireEvent.click(screen.getByRole("button", { name: /Rows with no category/ }));
    expect(within(await table()).getAllByRole("row")).toHaveLength(1 + 2);
  });

  it("pre-selects the suggestion with its why line, and Enter accepts it", async () => {
    setup();
    const t = await table();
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

  it("applies one pick to every row with the same payee", async () => {
    setup();
    await table();
    fireEvent.click(screen.getAllByRole("button", { name: "Use Food/Groceries" })[0]);
    fireEvent.click(await screen.findByRole("button", { name: /Same for all 2 rows with this payee/ }));
    expect(counter()).toMatch(/2 done/);
  });

  it("previews, asks for a confirm showing the exact change, applies, and shows Verified and the backup", async () => {
    const calls = setup();
    await table();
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
    fireEvent.click(screen.getByRole("button", { name: "Apply to MoneyWiz" }));
    const confirm = screen.getByRole("group", { name: "confirm apply" });
    expect(confirm.textContent).toMatch(/1 row.*Food\/Groceries/);
    const go = within(confirm).getByRole("button", { name: "Back up and apply" }) as HTMLButtonElement;
    expect(go.disabled).toBe(true);
    fireEvent.click(within(confirm).getByRole("checkbox"));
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
      category: "",
    }),
    row(12, {
      day: "2026-03-06",
      group: "own-move-candidate",
      cents: 5000,
      account: "Acct B",
      text: "in CANARY",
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

  it("shows how many items need a decision, from the same check the CLI prints", async () => {
    setup({ load: async () => wide });
    expect((await screen.findByText(/9 items need a decision/)).textContent).toMatch(/9/);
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
    await screen.findByText(/9 items need a decision/);
    open(/Accounts/);
    const t = await screen.findByRole("table", { name: "Accounts left out of net worth" });
    fireEvent.click(within(t).getByRole("button", { name: /Count this account \(4 rows\)/ }));
    fireEvent.click(within(t).getByRole("button", { name: /Leave it out \(3 rows\)/ }));
    expect(counter()).toMatch(/2 done/);
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await screen.findByLabelText("preview");
    expect(calls.stage[0].accounts).toEqual([{ name: "Card CANARY", net_worth: true }]);
    expect(calls.run[0].values).toEqual({ action: "edit", dry_run: true, accounts_file: "/x/a.toml" });
    fireEvent.click(screen.getByRole("button", { name: "Apply to MoneyWiz" }));
    const confirm = screen.getByRole("group", { name: "confirm apply" });
    expect(confirm.textContent).toMatch(/1 account counted in net worth/);
    fireEvent.click(within(confirm).getByRole("checkbox"));
    fireEvent.click(within(confirm).getByRole("button", { name: "Back up and apply" }));
    await waitFor(() => expect(calls.stage.length).toBe(2));
    expect(calls.run.at(-1)).toEqual({ values: { action: "edit", accounts_file: "/x/a.toml" }, confirm: true });
    expect(calls.stage[1].accepted_accounts).toEqual([{ account: "Bank CANARY", reason: "leave it out" }]);
  });

  it("calls a whole outlier month real with one click, and remembers every row in it", async () => {
    const calls = setup({ load: async () => wide });
    await screen.findByText(/9 items need a decision/);
    open(/Months/);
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

  it("pairs equal and opposite rows: one transfer, or two separate rows", async () => {
    const calls = setup({ load: async () => wide });
    await screen.findByText(/9 items need a decision/);
    open(/Moves/);
    fireEvent.click(await screen.findByRole("button", { name: /Yes, one transfer: Acct A to Acct B/ }));
    expect(counter()).toMatch(/2 done/);
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    fireEvent.click(await screen.findByRole("button", { name: "Save decisions" }));
    await waitFor(() => expect(calls.stage.length).toBe(1));
    expect(calls.stage[0].accepted.map((a) => a.reason)).toEqual(["transfer with Acct B", "transfer with Acct A"]);
  });

  it("accepts every suggested refund category at once", async () => {
    setup({
      load: async () => ({ ...data, rows: [row(21, { suggested: "A/B" }), row(22, { suggested: "C" }), row(23)] }),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Accept all 2 suggestions" }));
    expect(counter()).toMatch(/2 done/);
  });

  it("finds pairs and month buckets", () => {
    const a = row(1, { cents: -100, account: "A", day: "2026-03-01" });
    const b = row(2, { cents: 100, account: "B", day: "2026-03-05" });
    const c = row(3, { cents: 100, account: "B", day: "2026-04-05" });
    expect(pairMoves([a, b, c]).map(([x, y]) => [x.pk, y.pk])).toEqual([[1, 2]]);
    expect(monthBuckets([a, b, c]).map((x) => x.rows.length)).toEqual([2, 1]);
  });
});
