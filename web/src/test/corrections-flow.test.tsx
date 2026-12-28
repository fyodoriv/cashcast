import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { FixRows, MoneyWizCategories, BankSync as SyncData } from "../types";
import { BankSync } from "../views/BankSync";
import { Categories } from "../views/Categories";
import { FixCategories } from "../views/FixCategories";
import { cardData } from "./fixCardsFixture";
import fixture from "./fixture.json";

afterEach(() => {
  cleanup();
  localStorage.clear();
});

const categories = async () => fixture.moneywizCategories as unknown as MoneyWizCategories;
const saved = { action: "moneywiz", argv: [], exit: 0, output: "CANARY" };
async function review(data: FixRows = cardData, onChanged?: () => void) {
  const stage = vi.fn(async () => ({ edits: 1, remembered: 0 }));
  render(
    <FixCategories
      user="CANARY"
      onChanged={onChanged}
      api={{
        load: async () => data,
        categories,
        transfers: async () => ({ pairs: [] }),
        run: async () => saved,
        stage,
      }}
    />,
  );
  await screen.findByRole("group", { name: "Decide one row" });
  return stage;
}

it("puts the choices ahead of the trail and history, without binding Enter on their summary to a pick", async () => {
  const stage = await review();
  const options = screen.getByRole("list", { name: "Options" });
  const trail = screen.getByText("Money trail");
  expect(options.compareDocumentPosition(trail) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  const summary = screen.getByText(/Transaction details and history/);
  expect(summary.closest("details")?.open).toBe(false);
  expect(summary.closest("details")?.textContent).toContain("This payee before");
  expect(fireEvent.keyDown(summary, { key: "Enter" })).toBe(true);
  fireEvent.click(summary);
  expect(summary.closest("details")?.open).toBe(true);
  expect(screen.getByLabelText("batch count").textContent).toBe("0 decided, 3 left");
  expect(stage).not.toHaveBeenCalled();
});

it("keeps the merchant, processor uncertainty, conflicting categories and link risk visible before the choices", async () => {
  const row = cardData.rows[2];
  if (!row.story) throw new Error("Missing test story");
  const other = "CANARY OTHER CATEGORY";
  const story = { ...row.story, before_counts: [...row.story.before_counts, { category: other, count: 1 }] };
  await review({
    ...cardData,
    rows: [{ ...row, story, merchant: "CANARY MARKET", processor_hint: "CANARY HINT" }, cardData.rows[0]],
  });
  const options = screen.getByLabelText("Options");
  for (const item of [/CANARY MARKET/, /Unconfirmed/, /CANARY OTHER CATEGORY/]) {
    const line = screen.getByText(item);
    expect(line.closest("details")).toBeNull();
    expect(line.compareDocumentPosition(options) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  }
  fireEvent.click(screen.getByRole("button", { name: "Skip" }));
  const advice = screen.getByRole("region", { name: "My recommendation" });
  expect(advice.textContent).toContain("Move the link here");
  expect(advice.textContent).toContain("MoneyWiz already links");
  expect(advice.textContent).toContain("Likely");
  expect(advice.closest("details")).toBeNull();
  expect(screen.getByText("Money trail").closest("details")?.open).toBe(true);
});

it("offers the category list with no picks and a sticky preview only after a pick", async () => {
  const stage = await review();
  expect(screen.getByRole("link", { name: "Manage category names" }).getAttribute("href")).toBe("#/categories");
  expect(document.querySelector(".fixcard-bar")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: /Food > Groceries.*spending/ }));
  expect(screen.queryByRole("link", { name: "Manage category names" })).toBeNull();
  expect(screen.getByRole("button", { name: "Preview and apply" }).closest(".fixcard-bar")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Undo" }));
  expect(document.querySelector(".fixcard-bar")).toBeNull();
  expect(stage).not.toHaveBeenCalled();
});

it("shows which choices a bulk review will include and lets the user cancel", async () => {
  const row = cardData.rows[2];
  const stage = await review({ ...cardData, rows: [row, { ...row, pk: 4, gid: "CANARY4" }] });
  fireEvent.click(screen.getByRole("button", { name: "Review 2 sure suggestions" }));
  const preview = screen.getByRole("group", { name: "accept preview" });
  expect(within(preview).getByRole("heading").textContent).toBe("Review selected suggestions");
  fireEvent.click(within(preview).getAllByRole("checkbox")[0]);
  expect(within(preview).getByRole("button", { name: "Use the 1 suggestion" })).toBeTruthy();
  fireEvent.click(within(preview).getByRole("button", { name: "Cancel" }));
  expect(screen.getByLabelText("batch count").textContent).toBe("0 decided, 2 left");
  expect(stage).not.toHaveBeenCalled();
});

it("links category management to purchase review only before editing", async () => {
  render(<Categories user="CANARY" api={{ load: categories, run: vi.fn() }} />);
  const link = await screen.findByRole("link", { name: "Review transactions" });
  expect(link.getAttribute("href")).toBe("#/fixcategories");
  fireEvent.change(screen.getByLabelText("change Old"), { target: { value: "rename" } });
  expect(screen.queryByRole("link", { name: "Review transactions" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Preview plan" })).toBeNull();
  fireEvent.change(screen.getByLabelText("new name for Old"), { target: { value: "CANARY" } });
  expect(screen.getByRole("button", { name: "Preview plan" })).toBeTruthy();
});

it("distinguishes held work and unknown export age from a successful match", async () => {
  const data = fixture.bankSync as unknown as SyncData;
  const account = { ...data.accounts[0], held: "CANARY hold", daysOld: null, conflicts: 2 };
  const load = async () => ({ ...data, accounts: [account], links: { ...data.links, held: 1, toSend: 0 } });
  render(<BankSync user="CANARY" api={{ load, run: vi.fn() }} />);
  const article = await screen.findByRole("article");
  expect(within(article).getByRole("note").textContent).toContain("CANARY hold");
  expect(document.body.textContent).not.toMatch(/MoneyWiz matches your exports|Every linked export is from/);
  expect(article.textContent).toContain("Export age unknown");
  expect(article.textContent).toContain("2 to pick");
  expect(screen.queryByRole("button", { name: "Send to MoneyWiz" })).toBeNull();
});

it("refreshes the plan after applying a transaction, never when previewing or cancelling", async () => {
  const changed = vi.fn();
  await review(cardData, changed);
  fireEvent.click(screen.getByRole("button", { name: /Food > Groceries.*spending/ }));
  fireEvent.click(screen.getByRole("button", { name: "Preview and apply" }));
  fireEvent.click(await screen.findByRole("button", { name: "Apply to MoneyWiz" }));
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(changed).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Apply to MoneyWiz" }));
  fireEvent.click(screen.getByLabelText("Yes, change these rows in MoneyWiz"));
  fireEvent.click(screen.getByRole("button", { name: "Back up and apply" }));
  await waitFor(() => expect(changed).toHaveBeenCalledTimes(1));
});

it("refreshes the plan after a successful category migration", async () => {
  const changed = vi.fn();
  render(<Categories user="CANARY" onChanged={changed} api={{ load: categories, run: async () => saved }} />);
  fireEvent.click(await screen.findByLabelText(/Add to MoneyWiz/));
  fireEvent.click(screen.getByRole("button", { name: "Preview plan" }));
  fireEvent.click(await screen.findByRole("button", { name: "Apply to MoneyWiz" }));
  expect(changed).not.toHaveBeenCalled();
  fireEvent.click(screen.getByLabelText(/Yes, change my/));
  fireEvent.click(screen.getByRole("button", { name: "Back up and apply" }));
  await waitFor(() => expect(changed).toHaveBeenCalledTimes(1));
});

it("refreshes the plan only after the bank sync succeeds", async () => {
  const changed = vi.fn();
  const load = async () => fixture.bankSync as unknown as SyncData;
  const run = vi
    .fn()
    .mockResolvedValueOnce({ ...saved, exit: 1 })
    .mockResolvedValueOnce(saved);
  render(<BankSync user="CANARY" onChanged={changed} api={{ load, run }} />);
  const send = async () => {
    fireEvent.click(await screen.findByRole("button", { name: "Send to MoneyWiz" }));
    fireEvent.click(screen.getByLabelText(/Yes, add them/));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Send now" }));
    });
  };
  await send();
  await screen.findByRole("button", { name: "Send to MoneyWiz" });
  expect(changed).not.toHaveBeenCalled();
  await send();
  await waitFor(() => expect(changed).toHaveBeenCalledTimes(1));
});
