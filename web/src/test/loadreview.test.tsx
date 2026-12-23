import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LoadArea, useRead } from "../LoadStatus";
import type { Action, BankSync as BankSyncData } from "../types";
import { Actions, type ActionsApi } from "../views/Actions";
import { BankSync, type BankSyncApi } from "../views/BankSync";
import { type DocsApi, Documents } from "../views/Documents";
import fixture from "./fixture.json";

afterEach(cleanup);

const failed = { action: "moneywiz", argv: [], exit: 1, output: "MoneyWiz refused the send." };

describe("a command that exits non-zero is a failure, and its output stays", () => {
  it("Bank sync: never says done after a failed send", async () => {
    const api: BankSyncApi = { load: async () => fixture.bankSync as unknown as BankSyncData, run: async () => failed };
    render(<BankSync user="sam" api={api} />);
    fireEvent.click(await screen.findByRole("button", { name: "Send to MoneyWiz" }));
    fireEvent.click(screen.getByLabelText(/Yes, add them/));
    fireEvent.click(screen.getByRole("button", { name: "Send now" }));
    expect((await screen.findByLabelText("last result")).textContent).toMatch(/refused the send/);
    await waitFor(() =>
      expect(screen.getAllByRole("status").some((s) => /Failed/.test(s.textContent ?? ""))).toBe(true),
    );
    expect(screen.queryByText(/is done/)).toBeNull();
  });

  it("Actions: never says finished after a failed run, and the output shows", async () => {
    const catalog = fixture.actions as unknown as Action[];
    const api: ActionsApi = { list: async () => catalog, run: async () => ({ ...failed, action: "changes" }) };
    render(<Actions user="alex" api={api} />);
    fireEvent.click(await screen.findByText("Run changes"));
    await screen.findByText(/MoneyWiz refused the send/);
    expect(screen.getAllByRole("status").some((s) => /Failed/.test(s.textContent ?? ""))).toBe(true);
    expect(screen.queryByText(/finished\./)).toBeNull();
  });
});

describe("Cancel always works", () => {
  it("settles by itself when the loader ignores its signal", async () => {
    vi.useFakeTimers();
    function Probe() {
      const read = useRead<string[]>("p", () => new Promise<string[]>(() => {}));
      return (
        <LoadArea read={read} what="Reading rows" failed="Could not read rows.">
          {() => null}
        </LoadArea>
      );
    }
    render(<Probe />);
    await act(async () => void vi.advanceTimersByTime(21000));
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Cancel" })));
    expect(screen.getByText("You stopped this read.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
    vi.useRealTimers();
  });

  it("Documents passes its signal to the list read", async () => {
    const seen: (AbortSignal | undefined)[] = [];
    const api: DocsApi = {
      list: (_u: string, _q?: string, signal?: AbortSignal) => {
        seen.push(signal);
        return new Promise(() => {});
      },
      read: async () => ({ path: "", title: "", markdown: "" }),
      file: async () => "",
    };
    render(<Documents user="alex" api={api} />);
    await waitFor(() => expect(seen.length).toBeGreaterThan(0));
    expect(seen[0]).toBeInstanceOf(AbortSignal);
  });
});
