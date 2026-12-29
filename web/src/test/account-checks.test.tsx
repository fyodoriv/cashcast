import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { AccountChecks } from "../views/AccountChecks";
import { check, weeklyData } from "./weeklyTopFixture";

afterEach(cleanup);

it("puts a working destination on each open item before collapsed passes", () => {
  const status = weeklyData([
    check("ok", "Data", "pass"),
    ...["category-decisions", "data-check-items", "reminders-sync", "card-sign"].map((id) => check(id, "Data", "open")),
  ]).status;
  if (!status) throw new Error("Missing status");
  const onAutomatic = vi.fn();
  render(<AccountChecks status={status} onAutomatic={onAutomatic} />);
  expect(screen.getByRole("link", { name: "Fix categories" }).getAttribute("href")).toBe("#/fixcategories");
  expect(screen.getByRole("link", { name: "Review transfers" }).getAttribute("href")).toBe(
    "#/fixcategories?group=transfers-to-check",
  );
  expect(screen.getByText(/Review each transfer separately/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Card evidence" }));
  fireEvent.click(screen.getByRole("button", { name: "Sync status" }));
  expect(onAutomatic).toHaveBeenCalledTimes(2);
  expect(screen.getAllByText(/automatically/)).toHaveLength(2);
  expect(screen.getByText("Synthetic check ok").closest("details")?.open).toBe(false);
});
