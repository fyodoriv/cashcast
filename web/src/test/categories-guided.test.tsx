import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ActionResult, MoneyWizCategories } from "../types";
import { Categories, type CategoriesApi } from "../views/Categories";
import fixture from "./fixture.json";

afterEach(() => {
  cleanup();
  localStorage.clear();
  sessionStorage.clear();
});
const names = fixture.moneywizCategories as unknown as MoneyWizCategories;
const shared = {
  ...names.categories[0],
  path: "CANARY",
  shared: true,
  kinds: ["expense", "income"] as ("income" | "expense")[],
  variants: [
    { id: "first", kind: "expense", rows: 1, subcategories: 0 },
    { id: "second", kind: "income", rows: 2, subcategories: 0 },
  ] as { id: string; kind: "expense" | "income"; rows: number; subcategories: number }[],
};
const data = {
  ...names,
  categories: [shared, ...names.categories],
  suggestions: [...names.suggestions, { reason: "Rename one in MoneyWiz first", ops: [] }],
};
const result = (output: string, exit = 0): ActionResult => ({ action: "moneywiz", argv: [], exit, output });
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const show = (source: MoneyWizCategories, run: CategoriesApi["run"] = vi.fn()) => {
  render(<Categories user="CANARY" api={{ load: async () => source, run }} />);
  return screen.findByRole("region", { name: "Category question" });
};

describe("guided category names", () => {
  it("asks about ambiguous names first, advances through every issue once and lets the owner go back", async () => {
    const question = await show(data);
    expect(question.textContent).toContain("CANARY");
    expect(document.body.textContent).not.toMatch(/rename one in MoneyWiz/i);
    expect(screen.getByLabelText("Question progress").textContent).toMatch(/1 of 4/);
    fireEvent.click(within(question).getByRole("button", { name: "Keep both names" }));
    expect(question.textContent).toContain("Food/Coffee");
    fireEvent.click(button("Back"));
    expect(question.textContent).toContain("CANARY");
    for (let i = 0; i < 4; i++) fireEvent.click(button("Skip for now"));
    expect(screen.getByText(/4 skipped/)).toBeTruthy();
  });
  it("never replaces a waiting plan, and shows no migration file or command", async () => {
    const run = vi.fn<CategoriesApi["run"]>(async () => result("Migration 001-CANARY.toml: 1 add"));
    const pending = { ...names, pending: ["001-CANARY.toml"], pendingOps: [{ add: "Food/Coffee" }] };
    render(<Categories user="CANARY" api={{ load: async () => pending, run }} />);
    fireEvent.click(await screen.findByRole("button", { name: "Preview saved plan" }));
    await screen.findByRole("button", { name: "Back up and apply" });
    expect(run).toHaveBeenCalledTimes(1);
    expect(run.mock.calls[0]?.[2]).toMatchObject({ step: "migrate", dry_run: true });
    expect(run.mock.calls[0]?.[3]).toBe(false);
    expect(document.body.textContent).not.toMatch(/\.toml|bin\/cashcast/);
  });
  it("keeps a failed preview visible with a retry, verifies on confirmation and clears processed questions", async () => {
    let first = true;
    const run = vi.fn<CategoriesApi["run"]>(async (_u, _n, v, confirm) => {
      if (confirm) return result("Verified 1 of 1 changes.");
      if (v.dry_run) return result("Migration 001-CANARY.toml: 1 add");
      if (first) {
        first = false;
        return result("CANARY unavailable", 1);
      }
      return result("OK");
    });
    const question = await show(names, run);
    fireEvent.click(within(question).getByRole("button", { name: "Add category" }));
    fireEvent.click(button("Preview plan"));
    expect((await screen.findByRole("alert")).textContent).toMatch(/CANARY unavailable/);
    fireEvent.click(button("Preview plan"));
    const apply = await screen.findByRole("button", { name: "Back up and apply" });
    expect(run.mock.calls.every((c) => !c[3])).toBe(true);
    fireEvent.click(apply);
    await waitFor(() => expect(screen.getByText(/Category changes saved/)).toBeTruthy());
    expect(screen.queryByRole("button", { name: "Back up and apply" })).toBeNull();
  });
  it("binds a rename to the exact duplicate, with a unique suggestion and no raw identifier in the page", async () => {
    const run = vi.fn<CategoriesApi["run"]>(async () => result("1 rename"));
    await show(data, run);
    const input = screen.getByRole("textbox", { name: "New name" }) as HTMLInputElement;
    expect(input.value).toMatch(/CANARY/);
    fireEvent.change(input, { target: { value: "CANARY expense" } });
    fireEvent.click(button(/Rename “CANARY”/));
    fireEvent.click(button("Preview plan"));
    await screen.findByRole("button", { name: "Back up and apply" });
    expect(JSON.parse(String(run.mock.calls[0]?.[2].ops))).toEqual([
      { rename: "CANARY", to: "CANARY expense", source_id: "first" },
    ]);
    expect(screen.queryByText("first")).toBeNull();
  });

  it("only remembers an explicit keep for the same issue and person", async () => {
    await show(data);
    fireEvent.click(button("Keep both names"));
    fireEvent.click(button("Skip for now"));
    cleanup();
    expect((await show(data)).textContent).toContain("Food/Coffee");
    cleanup();
    const revised = {
      ...data,
      categories: [
        { ...shared, variants: shared.variants.map((v) => ({ ...v, rows: v.rows + 1 })) },
        ...names.categories,
      ],
    };
    expect((await show(revised)).textContent).toContain("CANARY");
    cleanup();
    render(<Categories user="CANARY2" api={{ load: async () => data, run: vi.fn() }} />);
    expect((await screen.findByRole("region", { name: "Category question" })).textContent).toContain("CANARY");
  });
  it("lets the owner review a generated plan one step at a time before replacing it", async () => {
    const run = vi.fn<CategoriesApi["run"]>(async () => result("1 add"));
    const pending = {
      ...names,
      pending: ["001-suggested.toml"],
      pendingOps: [{ add: "Food/Coffee" }, { delete: "Salary" }],
    };
    render(<Categories user="CANARY" api={{ load: async () => pending, run }} />);
    await screen.findByText("Included in the suggested plan.");
    fireEvent.click(button("Add category"));
    fireEvent.click(button("Skip for now"));
    expect(run).not.toHaveBeenCalled();
    fireEvent.click(button("Replace suggestions and preview"));
    await screen.findByRole("button", { name: "Back up and apply" });
    expect(JSON.parse(String(run.mock.calls[0]?.[2].ops))).toEqual([{ add: "Food/Coffee" }]);
    expect(run.mock.calls.every((c) => !c[3])).toBe(true);
  });

  it("shows both duplicate types and identifies the selected one in the preview", async () => {
    const run = vi.fn<CategoriesApi["run"]>(async () => result("1 rename"));
    await show(data, run);
    fireEvent.click(screen.getByRole("radio", { name: /Money you receive.*2 transactions/ }));
    fireEvent.click(button(/Rename “CANARY”/));
    expect(screen.getByRole("list", { name: "picked changes" }).textContent).toContain(
      "Money you receive · 2 transactions",
    );
    fireEvent.click(button("Preview plan"));
    await screen.findByRole("button", { name: "Back up and apply" });
    expect(JSON.parse(String(run.mock.calls[0]?.[2].ops))).toEqual([
      { rename: "CANARY", to: "CANARY (money in)", source_id: "second" },
    ]);
  });
  it("preserves a saved draft until the owner explicitly previews its replacement", async () => {
    const run = vi.fn<CategoriesApi["run"]>(async () => result("1 add"));
    const pending = { ...names, pending: ["001-web.toml"], pendingOps: [{ delete: "Salary" }] };
    render(<Categories user="CANARY" api={{ load: async () => pending, run }} />);
    fireEvent.click(await screen.findByRole("button", { name: "Review new choices instead" }));
    fireEvent.click(button("Add category"));
    expect(run).not.toHaveBeenCalled();
    fireEvent.click(button("Return to saved plan"));
    expect(screen.getByRole("list", { name: "picked changes" }).textContent).toMatch(/Salary/);
    fireEvent.click(button("Review new choices instead"));
    fireEvent.click(button("Replace saved plan and preview"));
    await screen.findByRole("button", { name: "Back up and apply" });
    expect(screen.queryByRole("button", { name: "Return to saved plan" })).toBeNull();
    expect(run.mock.calls[0]?.[2].step).toBe("new");
    expect(run.mock.calls.every((c) => !c[3])).toBe(true);
  });

  it("presents category counts and the undo check without writer paths or fingerprints", async () => {
    const run = vi.fn<CategoriesApi["run"]>(async () =>
      result(
        "Migration 01-web.toml\nThe tree matches (tree CANARYHASH).\n1 add, 0 rename, 0 move, 0 delete; 2 rows change category (2 row edits for the writer).\nRollback computed and checked: 1 steps.\nPlan saved for the writer: data/CANARYFILE",
      ),
    );
    await show(names, run);
    fireEvent.click(button("Add category"));
    fireEvent.click(button("Preview plan"));
    const details = await screen.findByLabelText("plan preview");
    expect(details.textContent).toMatch(/2 transactions/);
    expect(details.textContent).toMatch(/Undo checked/);
    expect(document.body.textContent).not.toMatch(/\.toml|migration |writer|CANARYHASH|CANARYFILE/i);
  });

  it("restores unapplied category and merge answers only for this tab's matching issue list", async () => {
    const run = vi.fn<CategoriesApi["run"]>(async () => result("Saved"));
    await show(data, run);
    fireEvent.click(button(/Rename “CANARY”/));
    fireEvent.change(screen.getByLabelText("change Old"), { target: { value: "merge" } });
    fireEvent.change(screen.getByLabelText("target for Old"), { target: { value: "Food" } });
    cleanup();
    await show(data, run);
    const plan = screen.getByRole("list", { name: "picked changes" });
    expect(plan.textContent).toMatch(/CANARY \(money out\)/);
    expect(plan.textContent).toContain('Merge "Old" into "Food"');
    expect(screen.queryByRole("button", { name: "Back up and apply" })).toBeNull();
    expect(run).not.toHaveBeenCalled();
    cleanup();
    await show({ ...data, tree: "CANARYCHANGED" });
    expect(screen.queryByRole("list", { name: "picked changes" })).toBeNull();
  });
  it("undoes a keep immediately, then clears the draft when the change succeeds", async () => {
    const run = vi.fn<CategoriesApi["run"]>(async () => result("Saved"));
    await show(data, run);
    fireEvent.click(button("Keep both names"));
    fireEvent.click(button("Undo last answer"));
    fireEvent.click(button(/Rename “CANARY”/));
    fireEvent.click(button("Preview plan"));
    fireEvent.click(await screen.findByRole("button", { name: "Back up and apply" }));
    await screen.findByText(/Category changes saved/);
    cleanup();
    await show(data);
    expect(screen.queryByRole("list", { name: "picked changes" })).toBeNull();
    expect(button("Keep both names")).toBeTruthy();
  });

  it("leaves ordinary unmatched names unchanged, offers each optionally, and preserves both queues' choices", async () => {
    const run = vi.fn<CategoriesApi["run"]>();
    const question = await show(data, run);
    expect(screen.getByText(/2 other MoneyWiz categories left unchanged/)).toBeTruthy();
    fireEvent.click(button(/Rename “CANARY”/));
    fireEvent.click(button("Review other names"));
    expect(screen.getByLabelText("Question progress").textContent).toMatch(/1 of 2/);
    expect(question.textContent).toContain("Food");
    fireEvent.click(button("Keep name"));
    expect(question.textContent).toContain("Old");
    fireEvent.change(screen.getByLabelText("New name"), { target: { value: "CANARY alternative" } });
    fireEvent.click(button("Use new name"));
    fireEvent.click(button("Back to main questions"));
    expect(question.textContent).toContain("Food/Coffee");
    const plan = screen.getByRole("list", { name: "picked changes" });
    expect(plan.textContent).toContain("CANARY (money out)");
    expect(plan.textContent).toContain("CANARY alternative");
    expect(run).not.toHaveBeenCalled();
    cleanup();
    await show(data, run);
    expect(screen.getByRole("list", { name: "picked changes" }).textContent).toContain("CANARY alternative");
  });
  it("keeps a concrete warning in the main review even without a proposed edit", async () => {
    const question = await show({
      ...names,
      missing: [],
      suggestions: [{ reason: '"Old" has links to scheduled transactions. Delete it in MoneyWiz.', ops: [] }],
    });
    expect(question.textContent).toContain("scheduled transactions");
    expect(screen.getByLabelText("Question progress").textContent).toMatch(/1 of 1/);
    expect(screen.queryByText(/Delete it in MoneyWiz/i)).toBeNull();
  });

  it("shows what will change and suggests renaming the less used branch, counting child transactions", async () => {
    const category = {
      ...shared,
      path: "Group/CANARY",
      variants: [
        { ...shared.variants[0], rows: 1, subcategories: 2, totalRows: 36, childNames: ["Fruit", "Snacks"] },
        { ...shared.variants[1], rows: 2, subcategories: 0, totalRows: 2, childNames: [] },
      ],
    };
    const question = await show({ ...data, categories: [category, ...names.categories] });
    expect(question.textContent).toContain("MoneyWiz has two categories called “Group/CANARY”");
    expect(question.textContent).toContain("36 transactions");
    expect(question.textContent).toContain("Fruit");
    expect(question.textContent).toContain("Snacks");
    expect(question.textContent).toContain("No money moves");
    expect((screen.getByRole("radio", { name: /Money you receive/ }) as HTMLInputElement).checked).toBe(true);
    expect(question.textContent).toContain("Group/CANARY → Group/CANARY (money in)");
    fireEvent.click(button(/Rename “Group\/CANARY”/));
    const plan = screen.getByRole("list", { name: "picked changes" });
    expect(plan.textContent).toContain("Money you receive");
    expect(plan.textContent).toContain("Group/CANARY → Group/CANARY (money in)");
  });
  it("numbers identical copies and waits for a choice if usage is tied", async () => {
    const category = { ...shared, variants: shared.variants.map((v) => ({ ...v, rows: 2, kind: "expense" as const })) };
    await show({ ...data, categories: [category, ...names.categories] });
    expect(
      screen.getAllByRole("radio", { name: /Money you spend/ }).every((r) => !(r as HTMLInputElement).checked),
    ).toBe(true);
    expect((button(/Rename “CANARY”/) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(screen.getByRole("radio", { name: /Money you spend.*2 of 2/ }));
    expect((screen.getByLabelText("New name") as HTMLInputElement).value).toContain("2");
  });
  it("preserves an existing rename draft when child examples first arrive", async () => {
    await show(data);
    fireEvent.change(screen.getByLabelText("New name"), { target: { value: "Owner draft" } });
    fireEvent.click(button(/Rename “CANARY”/));
    cleanup();
    const revised = { ...shared, variants: shared.variants.map((v) => ({ ...v, totalRows: v.rows, childNames: [] })) };
    await show({ ...data, categories: [revised, ...names.categories] });
    expect(screen.getByRole("list", { name: "picked changes" }).textContent).toContain("Owner draft");
  });
});

describe("transaction context when choosing a name", () => {
  const example = (index: number) => ({
    date: `2026-05-${String((index % 28) + 1).padStart(2, "0")}`,
    account: "CANARY source",
    currency: "CAD",
    cents: 12345,
    description: `CANARY merchant ${index}`,
    path: "CANARY/child",
    split: false,
  });
  const source = {
    ...data,
    transactions: {
      first: [{ ...example(1), description: "  ", cents: -2345, split: true }],
      second: Array.from({ length: 9 }, (_, i) => example(i)),
      "path:CANARY": [{ ...example(1), description: "CANARY ambiguous" }],
      "path:Old": [{ ...example(1), path: "Old", description: "CANARY old entry" }],
    },
  };
  it("shows three newest per choice without mixing equal names, and expands nine without selecting a different copy", async () => {
    const run = vi.fn<CategoriesApi["run"]>();
    const question = await show(source, run);
    const list = within(question).getByRole("list", { name: "Transactions for Money you receive" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(3);
    expect(within(list).getAllByRole("listitem")[0].textContent).toMatch(/CANARY merchant 8/);
    expect(list.textContent).toContain("May 9, 2026");
    expect(list.textContent).toContain("CANARY source");
    expect(list.textContent).toContain("CANARY/child");
    expect(list.textContent).toContain("+123.45 CAD");
    expect(question.textContent).not.toContain("CANARY ambiguous");
    const spending = within(question).getByRole("list", { name: "Transactions for Money you spend" });
    expect(spending.textContent).toContain("Merchant unavailable");
    expect(spending.textContent).toContain("-23.45 CAD");
    expect(spending.textContent).toMatch(/Split.*whole transaction/i);
    fireEvent.click(button("Show all 9 transactions"));
    expect(within(list).getAllByRole("listitem")).toHaveLength(9);
    expect((screen.getByRole("radio", { name: /Money you spend/ }) as HTMLInputElement).checked).toBe(true);
    expect(run).not.toHaveBeenCalled();
    fireEvent.click(button("Keep both names"));
    fireEvent.click(button("Add category"));
    expect(JSON.stringify([localStorage, sessionStorage])).not.toMatch(/CANARY (?:merchant|source|old entry)|12345/);
    fireEvent.click(button("Review other names"));
    fireEvent.click(button("Skip for now"));
    expect(question.textContent).toContain("CANARY old entry");
  });

  it("pages long transaction lists and returns to newest without putting hundreds of rows on screen", async () => {
    const many = { ...data, transactions: { second: Array.from({ length: 203 }, (_, i) => example(i)) } };
    const question = await show(many);
    const list = within(question).getByRole("list", { name: "Transactions for Money you receive" });
    fireEvent.click(button("Browse 203 transactions"));
    expect(within(list).getAllByRole("listitem")).toHaveLength(20);
    fireEvent.click(button("Next 20"));
    expect(question.textContent).toContain("21–40 of 203");
    fireEvent.click(button("Show latest 3"));
    expect(within(list).getAllByRole("listitem")).toHaveLength(3);
    expect(question.textContent).toContain("Transaction details unavailable");
  });
});

describe("category creation evidence", () => {
  const info = {
    path: "CANARY",
    kind: "income",
    rows: 2,
    imported: 2,
    splits: 0,
    status: "unknown" as const,
    reason: "CANARY: no creation record",
  };
  const history = {
    ...data,
    origins: {
      first: { ...info, kind: "expense", reason: "CANARY: no creation record" },
      second: {
        ...info,
        status: "likely" as const,
        reason: "CANARY: timing clue",
        suggestedFix: "CANARY: review the refunds",
      },
      "node:private": {
        ...info,
        status: "cashcast" as const,
        path: "CANARY/Child",
        reason: "CANARY: exact creation record",
      },
    },
  };
  it("shows creation evidence by exact copy, distinguishes imported rows and includes nested evidence", async () => {
    const run = vi.fn<CategoriesApi["run"]>();
    const question = await show(history, run);
    expect(question.textContent).toContain("Creator unknown");
    expect(question.textContent).toContain("Possible Cashcast addition");
    expect(question.textContent).toContain("CANARY: timing clue");
    expect(question.textContent).toContain("CANARY: review the refunds");
    expect(question.textContent).toContain(
      "Cashcast imported 2 of 2 transactions now in this category or its subcategories",
    );
    expect(question.textContent).not.toContain("Created by Cashcast");
    fireEvent.click(screen.getByText(/Category creation history/));
    const historyList = screen.getByRole("list", { name: "Category creation evidence" });
    expect(historyList.textContent).toContain("CANARY/Child");
    expect(historyList.textContent).toContain("Created by Cashcast");
    expect(historyList.textContent).not.toContain("node:private");
    expect(screen.getByRole("link", { name: "Review these transactions in Fix categories" }).getAttribute("href")).toBe(
      "#/fixcategories",
    );
    fireEvent.click(button("Keep both names"));
    fireEvent.click(button("Add category"));
    expect(JSON.stringify([localStorage, sessionStorage])).not.toMatch(/CANARY:|node:private/);
    expect(run).not.toHaveBeenCalled();
  });
  it.each([
    ["income", "positive"],
    ["expense", "negative"],
  ])("describes the %s filter by sign in the question and preview", async (only, direction) => {
    const source = {
      ...names,
      suggestions: [{ reason: "All payments are income", ops: [{ move: "Old", only, to: "Food" }] }],
    };
    const question = await show(source);
    expect(question.textContent).toContain(`only ${direction} amounts`);
    expect(question.textContent).not.toContain("All payments are income");
    expect(question.textContent).toMatch(/refund/i);
    fireEvent.click(button("Move transactions"));
    expect(screen.getByRole("list", { name: "picked changes" }).textContent).toContain(`only ${direction} amounts`);
  });
  it("does not offer a bulk move for known split payments", async () => {
    const source = {
      ...names,
      origins: { "path:Old": { ...info, path: "Old", splits: 1 } },
      suggestions: [{ reason: "CANARY", ops: [{ move: "Old", only: "income", to: "Food" }] }],
    };
    const question = await show(source);
    expect(question.textContent).toMatch(/split/i);
    expect(screen.queryByRole("button", { name: "Move transactions" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Preview plan" })).toBeNull();
  });
});
