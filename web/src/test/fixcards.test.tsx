import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { FixStageRequest, MoneyWizCategories } from "../types";
import { FixCategories, type FixCategoriesApi } from "../views/FixCategories";
import { CANARY, cardData } from "./fixCardsFixture";

beforeEach(() => localStorage.clear());
afterEach(cleanup);

function setup() {
  const staged: FixStageRequest[] = [];
  const api: FixCategoriesApi = {
    load: async () => cardData,
    categories: async () =>
      ({
        categories: [
          { path: "Food/Groceries", kind: "expense" },
          { path: "Pay/Salary", kind: "income" },
        ],
      }) as unknown as MoneyWizCategories,
    transfers: async () => ({ pairs: [] }),
    stage: async (_u, req) => {
      staged.push(req);
      return { edits: req.edits.length, remembered: req.accepted.length };
    },
    run: async () => ({ action: "moneywiz", argv: [], exit: 0, output: "preview text" }),
  };
  render(<FixCategories user="alex" api={api} />);
  return staged;
}

const title = () => screen.getByRole("heading", { level: 3, name: /\$/ }).textContent;
const position = () => screen.getByRole("status", { name: "card position" }).textContent;
const box = () => screen.getByRole("group", { name: "Decide one row" });
const ready = () => screen.findByRole("group", { name: "Decide one row" });
const option = (name: RegExp) => screen.getByRole("button", { name });

describe("Fix categories, one card at a time", () => {
  it("is the default view, easiest first, with every deciding fact and no click", async () => {
    setup();
    await ready();
    expect(screen.queryByRole("table")).toBeNull();
    // The sure row comes first, though it is the older one.
    expect(position()).toMatch(/1 of 3/);
    expect(title()).toBe(`$12.00 left Alpha ${CANARY}`);
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    const text = document.body.textContent ?? "";
    for (const part of [
      "$456.00 came into Alpha",
      "Sunday, Mar 8, 2026",
      "No category yet",
      "Added by cashcast from a bank file",
      "Transfer between accounts.",
      "Bank's text: moneymovement transfer",
      "MoneyWiz already links that money to Charlie",
      "Possible other side",
      "already a transfer with Charlie",
      "What it is linked to",
      "Likely",
    ])
      expect(text).toContain(part);
    expect(text).not.toMatch(/no matching row/);
    expect(document.querySelector("details.fix-more")).toBeNull();
  });

  it("records one tap, moves on at once, shows Undo, and writes nothing", async () => {
    const staged = setup();
    await ready();
    fireEvent.click(option(/Food > Groceries.*spending/));
    expect(position()).toMatch(/2 of 3/);
    expect(screen.getByRole("status", { name: "last pick" }).textContent).toContain("Food > Groceries");
    expect(screen.getByRole("status", { name: "batch count" }).textContent).toBe("1 decided, 2 left");
    expect(staged).toHaveLength(0);
    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    expect(position()).toMatch(/1 of 3/);
    expect(screen.getByRole("status", { name: "batch count" }).textContent).toBe("0 decided, 3 left");
  });

  it("picks with the number keys and Enter, then sums up the picks before the apply", async () => {
    const staged = setup();
    await ready();
    fireEvent.keyDown(box(), { key: "Enter" });
    expect(position()).toMatch(/2 of 3/);
    fireEvent.keyDown(box(), { key: "1" });
    fireEvent.keyDown(box(), { key: "1" });
    expect(position()).toMatch(/3 of 3 decided/);
    expect(screen.getByRole("heading", { name: "You decided every row here" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Preview the picks" }));
    await waitFor(() => expect(screen.getByLabelText("preview").textContent).toContain("preview text"));
    // Enter took the sure category; "1" took "leave" and then the link.
    expect(staged[0].edits.map((e) => e.category || e.other_gid).sort()).toEqual(["Food/Groceries", "o2"]);
  });

  it("links the other row with one tap when one click can", async () => {
    const staged = setup();
    await ready();
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    fireEvent.click(option(/It is a transfer from Bravo/));
    fireEvent.click(screen.getByRole("button", { name: "Preview and apply" }));
    await waitFor(() => expect(staged.length).toBe(1));
    expect(staged[0].edits[0]).toMatchObject({ transfer_with: `Bravo ${CANARY}`, other_gid: "o2" });
  });

  it("offers Another category and Decide later on every card", async () => {
    setup();
    await ready();
    fireEvent.click(option(/Another category/));
    fireEvent.change(screen.getByRole("combobox", { name: "Category" }), { target: { value: "sal" } });
    fireEvent.keyDown(screen.getByRole("combobox", { name: "Category" }), { key: "Enter" });
    expect(screen.getByRole("status", { name: "last pick" }).textContent).toContain("Pay > Salary");
    fireEvent.click(option(/Decide later/));
    expect(position()).toMatch(/3 of 3/);
    expect(screen.getByRole("status", { name: "batch count" }).textContent).toBe("1 decided, 2 left");
  });

  it("accepts all the sure ones only after the preview list", async () => {
    setup();
    await ready();
    fireEvent.click(screen.getByRole("button", { name: "Accept all 1 sure one" }));
    expect(screen.getByRole("list", { name: "accept rows" }).textContent).toContain("Food > Groceries");
    expect(screen.getByRole("status", { name: "batch count" }).textContent).toBe("0 decided, 3 left");
    fireEvent.click(screen.getByRole("button", { name: "Use the 1 suggestion" }));
    expect(screen.getByRole("status", { name: "batch count" }).textContent).toBe("1 decided, 2 left");
  });

  it("keeps the table under See all rows", async () => {
    setup();
    await ready();
    fireEvent.click(screen.getByRole("button", { name: "See all rows" }));
    expect(screen.getByRole("table", { name: "Rows to fix" }).textContent).toContain("moneymovement transfer");
    fireEvent.click(screen.getByRole("button", { name: "Decide one at a time" }));
    await ready();
  });
});
