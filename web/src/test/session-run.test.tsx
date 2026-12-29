// @vitest-environment-options {"url":"http://127.0.0.1:9001/"}
import { act, cleanup, render, renderHook, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import App from "../App";
import { startWeekly } from "../api";
import { useSessionRun } from "../useSessionRun";

afterEach(() => {
  cleanup();
  sessionStorage.clear();
  vi.unstubAllGlobals();
  history.replaceState(null, "", "/");
});

it("does not finish an Orca launch after navigating away", async () => {
  location.hash = "#/weekly?open=orca";
  const read = { size: 37, text: async () => `${"A".repeat(32)}\ncase` } as File;
  const opening = startWeekly(read);
  location.hash = "#/review";
  await expect(opening).rejects.toThrow();
  expect(sessionStorage.length).toBe(0);
  expect(location.hash).toBe("#/review");
});

it("opens the weekly report in this tab and clears the launch marker", async () => {
  location.hash = "#/weekly?open=orca";
  await startWeekly({ size: 37, text: async () => `${"B".repeat(32)}\ncase` } as File);
  expect(location.hash).toBe("#/weekly");
  expect(sessionStorage.length).toBe(2);
  expect(sessionStorage.getItem("cashcast-person")).toBe("case");
});

it("never shows another person's stage while the next read is pending", async () => {
  const fetch = vi
    .fn()
    .mockResolvedValueOnce({
      ok: true,
      json: async () => ({ running: true, done: [], failed: [], stage: "Forecast" }),
    })
    .mockImplementation(() => new Promise(() => {}));
  vi.stubGlobal("fetch", fetch);
  const { result, rerender, unmount } = renderHook((user: string) => useSessionRun(user), { initialProps: "alex" });
  await waitFor(() => expect(result.current?.stage).toBe("Forecast"));
  act(() => rerender("sam"));
  expect(result.current).toBeNull();
  expect(fetch.mock.calls[0][1].signal.aborted).toBe(true);
  unmount();
  expect(fetch.mock.calls[1][1].signal.aborted).toBe(true);
});

it("requests only the selected person's plan when two profiles are ready", async () => {
  location.hash = "#/weekly?open=orca";
  await startWeekly({ size: 37, text: async () => `${"C".repeat(32)}\ncase` } as File);
  const fetch = vi
    .fn()
    .mockResolvedValueOnce({
      ok: true,
      json: async () => [
        { name: "alex", ready: true },
        { name: "case", ready: true },
      ],
    })
    .mockImplementation(() => new Promise(() => {}));
  vi.stubGlobal("fetch", fetch);
  render(<App />);
  await waitFor(() => expect(fetch.mock.calls.map(([url]) => url)).toContain("/api/plan?user=case"));
  expect(fetch.mock.calls.map(([url]) => url)).not.toContain("/api/plan?user=alex");
});
