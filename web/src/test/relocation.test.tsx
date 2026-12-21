import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { RelocationData, RelocationRow, RelocationScenario } from "../types";
import { Relocation, type RelocationApi } from "../views/Relocation";

afterEach(cleanup);

const scenario: RelocationScenario = {
  name: "",
  gross: 78000,
  rent: 2150,
  spending: 950,
  baseline: "toronto",
  restriction: "ON",
  provider: "official",
  mode: "cities",
};

const toronto: RelocationRow = {
  id: "toronto",
  place: "Toronto",
  region: "Ontario",
  allowed: true,
  tax: 1400,
  payroll: 400,
  net: 4700,
  rent: 2150,
  spending: 950,
  total: 3100,
  savings: 1600,
  delta: 0,
  sources: ["Rent entered on 2026-10-02", "Income tax (https://example.com/tax)"],
  notes: ["Rent figures conflict with the latest survey."],
};

const calgary: RelocationRow = {
  ...toronto,
  id: "calgary",
  place: "Calgary",
  region: "Alberta",
  allowed: false,
  rent: null,
  total: null,
  savings: null,
  delta: null,
  sources: ["Numbeo self-reported costs, checked 2026-10-01"],
  notes: ["Personal estimate for rent, from https://example.com/listing."],
};

const data: RelocationData = {
  scenario,
  rows: [toronto, calgary],
  cities: [toronto, calgary],
  saved: [],
  notes: ["Estimates use a fixed gross salary."],
  asOf: "2026-10-02",
};

const change = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });
const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));

describe("Relocation", () => {
  it("shows the baseline, unavailable costs, excluded places and dated sources", async () => {
    const api: RelocationApi = { load: async () => data, run: vi.fn() };
    render(<Relocation user="demo" api={api} />);

    const table = await screen.findByRole("table", { name: "Monthly comparison" });
    const [, current, excluded] = within(table).getAllByRole("row");
    expect(current.textContent).toMatch(/Toronto.*Current city.*\$4,700.*\$2,150.*\$950.*\$3,100.*\$1,600/);
    expect(excluded.textContent).toMatch(/Calgary.*Outside employer limit.*—/);
    expect(screen.getByText("Rent entered on Oct 2, 2026")).toBeTruthy();
    expect(screen.getByText(/Rent figures conflict/)).toBeTruthy();
    expect(screen.getByText(/Numbeo self-reported costs/)).toBeTruthy();
    expect(screen.getByText("Income tax", { selector: "a" }).getAttribute("href")).toBe("https://example.com/tax");
    expect(screen.getByText(/Personal estimate for rent/).querySelector("a")).toBeNull();
  });

  it("compares changed inputs, saves a scenario, then reopens it from another page visit", async () => {
    const saved: RelocationScenario[] = [];
    const run = vi.fn<RelocationApi["run"]>(async (_user, action, input) => {
      if (action === "save") saved.push({ ...input, updated: data.asOf });
      return { ...data, scenario: input, saved: [...saved] };
    });
    const api: RelocationApi = { load: async () => ({ ...data, saved: [...saved] }), run };
    const { unmount } = render(<Relocation user="demo" api={api} />);

    await screen.findByRole("spinbutton", { name: "Gross salary per year (CAD)" });
    change("Gross salary per year (CAD)", "90000");
    change("Current spending without rent per month (CAD)", "");
    change("Places to compare", "countries");
    change("Employer allows work from", "any");
    change("Cost source", "livingcost");
    change("UK income tax", "8800");
    expect(screen.getByText(/Inputs changed/)).toBeTruthy();
    click("Compare places");
    const updated = {
      ...scenario,
      gross: 90000,
      spending: null,
      mode: "countries",
      restriction: "any",
      provider: "livingcost",
      gbTax: 8800,
    };
    expect(run).toHaveBeenCalledWith("demo", "compare", updated);
    await waitFor(() => expect(screen.queryByText(/Inputs changed/)).toBeNull());

    change("Scenario name", "Test move");
    click("Save scenario");
    expect(await screen.findByText("Saved “Test move” on this device.")).toBeTruthy();
    unmount();

    render(<Relocation user="demo" api={api} />);
    await screen.findByLabelText("Open a saved scenario");
    change("Open a saved scenario", "Test move");
    await waitFor(() => {
      expect((screen.getByLabelText("Scenario name") as HTMLInputElement).value).toBe("Test move");
      expect((screen.getByLabelText("Gross salary per year (CAD)") as HTMLInputElement).value).toBe("90000");
    });
    expect(run).toHaveBeenLastCalledWith("demo", "compare", { ...updated, name: "Test move", updated: data.asOf });
  });

  it("keeps zero and a blank amount distinct and retains city estimates when switching the comparison", async () => {
    const run = vi.fn<RelocationApi["run"]>(async (_user, _action, input) => ({ ...data, scenario: input }));
    render(<Relocation user="demo" api={{ load: async () => data, run }} />);

    const rent = "Calgary rent per month (CAD)";
    const date = "Calgary estimate date";
    fireEvent.click(await screen.findByText("Use your own city cost estimates"));
    expect(screen.queryByLabelText("Toronto rent per month (CAD)")).toBeNull();
    change(rent, "0");
    expect((screen.getByLabelText(date) as HTMLInputElement).value).toBe(data.asOf);
    change("Calgary source (optional)", "Test listing");
    change(date, "2026-10-01");
    expect(screen.getByText(/Inputs changed/)).toBeTruthy();

    change("Current city", "calgary");
    expect(screen.queryByLabelText(rent)).toBeNull();
    change("Current city", "toronto");
    change("Places to compare", "countries");
    expect(screen.queryByLabelText(rent)).toBeNull();
    change("Places to compare", "cities");
    fireEvent.click(screen.getByText("Use your own city cost estimates"));
    expect((screen.getByLabelText(rent) as HTMLInputElement).value).toBe("0");

    click("Compare places");
    expect(run).toHaveBeenCalledWith("demo", "compare", {
      ...scenario,
      provider: "livingcost",
      estimates: { calgary: { rent: 0, spending: null, source: "Test listing", date: "2026-10-01" } },
    });
    await waitFor(() => expect(screen.queryByText(/Inputs changed/)).toBeNull());

    click("Reset Calgary estimate");
    expect(screen.queryByLabelText(date)).toBeNull();
    expect(screen.getByText(/Inputs changed/)).toBeTruthy();
    click("Compare places");
    expect(run.mock.lastCall?.[2].estimates).toBeUndefined();
    await waitFor(() => expect(screen.queryByText(/Inputs changed/)).toBeNull());

    change(rent, "100");
    change(rent, "");
    expect(screen.queryByLabelText(date)).toBeNull();
    expect(screen.queryByText(/Inputs changed/)).toBeNull();
  });

  it("retains the source and date when replacing the last amount", async () => {
    render(<Relocation user="demo" api={{ load: async () => data, run: vi.fn() }} />);
    fireEvent.click(await screen.findByText("Use your own city cost estimates"));
    const rent = "Calgary rent per month (CAD)";
    change(rent, "200");
    change("Calgary source (optional)", "Test listing");
    change("Calgary estimate date", "2026-09-03");
    change(rent, "");
    change(rent, "250");
    expect((screen.getByLabelText("Calgary source (optional)") as HTMLInputElement).value).toBe("Test listing");
    expect((screen.getByLabelText("Calgary estimate date") as HTMLInputElement).value).toBe("2026-09-03");
  });

  it("keeps invalid estimates visible until corrected", async () => {
    render(<Relocation user="demo" api={{ load: async () => data, run: vi.fn() }} />);
    fireEvent.click(await screen.findByText("Use your own city cost estimates"));
    change("Calgary rent per month (CAD)", "200");
    change("Calgary estimate date", "");
    change("Places to compare", "countries");
    expect((screen.getByLabelText("Places to compare") as HTMLSelectElement).value).toBe("cities");
    change("Current city", "calgary");
    expect((screen.getByLabelText("Current city") as HTMLSelectElement).value).toBe("toronto");
  });

  it("shows sync progress and keeps the draft if price sync fails", async () => {
    let rejectSync: ((error: Error) => void) | undefined;
    const run = vi.fn<RelocationApi["run"]>(
      () =>
        new Promise((_resolve, reject) => {
          rejectSync = reject;
        }),
    );
    render(<Relocation user="demo" api={{ load: async () => data, run }} />);

    await screen.findByRole("spinbutton", { name: "Gross salary per year (CAD)" });
    change("Gross salary per year (CAD)", "90500");
    click("Sync prices");
    expect(run).toHaveBeenCalledWith("demo", "sync", { ...scenario, gross: 90500 });
    expect(screen.getByRole("button", { name: "Syncing prices…" }).closest("fieldset")?.disabled).toBe(true);
    rejectSync?.(new Error("Price source unavailable"));
    expect((await screen.findByRole("alert")).textContent).toBe("Price source unavailable");
    expect((screen.getByLabelText("Gross salary per year (CAD)") as HTMLInputElement).value).toBe("90500");
    expect(screen.getByRole("button", { name: "Sync prices" }).closest("fieldset")?.disabled).toBe(false);
  });
});
