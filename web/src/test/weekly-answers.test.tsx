import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { AutomaticChecks } from "../views/WeeklyAnswers";
import { check, weeklyData } from "./weeklyTopFixture";

afterEach(cleanup);

function sample() {
  const data = weeklyData([check("reminders-sync", "Tasks", "open")]);
  const missing = { value: null, asOf: null, source: null, reason: "No confirmed payment date." };
  const balance = { value: -312, asOf: data.today, source: "Bank", reason: null };
  data.automatic = [
    { provider: "td", kind: "card", balance, payment: missing, scheduled: missing, funding: missing },
    {
      provider: "wealthsimple",
      kind: "chequing",
      balance: { ...balance, value: 3257 },
      payment: missing,
      scheduled: missing,
      funding: missing,
    },
  ];
  data.actions.payments = [
    { asOf: data.today, subject: "Test card", status: "Hold", next: "CANARY instruction", evidence: "Charge pending." },
  ];
  return data;
}

it("shows dated facts without asking for balances, exposing instructions or starting a sync", () => {
  render(<AutomaticChecks data={sample()} />);
  const panel = screen.getByRole("region", { name: "Automatic checks" });
  expect(panel.querySelector("input,select,textarea,form,button")).toBeNull();
  expect(panel.textContent).toContain("Charge pending.");
  expect(panel.textContent).toContain("$3.12 in credit");
  expect(panel.textContent).toContain("$32.57");
  expect(panel.textContent).toContain("No confirmed payment date.");
  expect(panel.textContent).toContain("Reminders and Calendar");
  expect(panel.textContent).not.toMatch(/CANARY|Covered|Up to date|Payroll cleared/);
});

it("hides expired amounts, old notes and saved reports", () => {
  const data = sample();
  data.today = "2026-01-05";
  const { container, rerender } = render(<AutomaticChecks data={data} />);
  expect(container.textContent).not.toMatch(/Charge pending|3\.12|32\.57/);
  rerender(<AutomaticChecks data={{ ...sample(), live: false }} />);
  expect(container.textContent).toBe("");
});

it("recognises current coverage and a verified sync independently", () => {
  const data = sample();
  const row = data.automatic?.[0];
  if (!row) throw Error("fixture");
  row.balance.value = 312;
  row.payment = { ...row.balance, value: "Covered" };
  data.status = weeklyData([check("reminders-sync", "Tasks", "pass")]).status;
  render(<AutomaticChecks data={data} />);
  expect(screen.getByText(/3\.12 owed/)).toBeTruthy();
  expect(screen.getByText("Covered")).toBeTruthy();
  expect(screen.getByText("Up to date")).toBeTruthy();
});

it("uses the two local previews instead of treating the task count as a sync", () => {
  const data = sample();
  data.syncPreview = { reminders: 4, calendar: 2 };
  const { container } = render(<AutomaticChecks data={data} />);
  expect(container.textContent).toContain("4 reminders and 2 calendar events");
  expect(container.textContent).toContain("Sync unverified");
  expect(container.textContent).not.toContain("Up to date");
});
