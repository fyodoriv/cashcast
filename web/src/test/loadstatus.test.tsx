import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LoadArea, type Step, TaskButton, TaskNote, useRead, useTask } from "../LoadStatus";

/** One read whose answer the test controls. */
function control<T>() {
  const calls: { resolve: (v: T) => void; reject: (e: Error) => void; signal: AbortSignal }[] = [];
  const load = (signal: AbortSignal) =>
    new Promise<T>((resolve, reject) => {
      calls.push({ resolve, reject, signal });
      signal.addEventListener("abort", () => reject(new Error("aborted")));
    });
  return { calls, load };
}

function Probe({
  id = "a",
  load,
  progress,
  empty,
}: {
  id?: string;
  load: (s: AbortSignal) => Promise<string[]>;
  progress?: (route: string) => Promise<Step | undefined>;
  empty?: boolean;
}) {
  const read = useRead(`probe|${id}`, load, { route: "/api/weekly", progress });
  return (
    <>
      <button type="button" onClick={read.reload}>
        again
      </button>
      <LoadArea
        read={read}
        what="Reading your MoneyWiz rows"
        failed="Could not read your MoneyWiz rows."
        minHeight="9rem"
        isEmpty={empty ? (d) => d.length === 0 : undefined}
        empty="No rows yet."
      >
        {(d) => (
          <ul aria-label="rows">
            {d.map((x) => (
              <li key={x}>{x}</li>
            ))}
          </ul>
        )}
      </LoadArea>
    </>
  );
}

const tick = (ms: number) => act(async () => void vi.advanceTimersByTime(ms));
const settle = (fn: () => void) => act(async () => void fn());
const words = () => document.querySelector(".load-words")?.textContent ?? "";

beforeEach(() => vi.useFakeTimers({ now: new Date(2026, 11, 22, 18, 5, 0) }));
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("a read shows every state", () => {
  it("shows nothing under 0.3 s, so a fast read does not flicker", async () => {
    const c = control<string[]>();
    render(<Probe load={c.load} />);
    await tick(250);
    expect(words()).toBe("");
    expect(document.querySelector(".load-skeleton")).toBeNull();
    await settle(() => c.calls[0].resolve(["r1"]));
    expect(screen.getByLabelText("rows").textContent).toBe("r1");
    expect(words()).toBe("");
  });

  it("names what it reads, in a placeholder the size of the content", async () => {
    const c = control<string[]>();
    render(<Probe load={c.load} />);
    await tick(350);
    expect(words()).toBe("Reading your MoneyWiz rows…");
    expect((document.querySelector(".load-skeleton") as HTMLElement).style.minHeight).toBe("9rem");
    expect(document.querySelector(".load-area")?.getAttribute("aria-busy")).toBe("true");
    expect(screen.queryByText(/\d+ s$/)).toBeNull();
  });

  it("adds the seconds and the engine's real step after 3 s, and no step when the engine reports none", async () => {
    const c = control<string[]>();
    const progress = vi.fn(async (): Promise<Step | undefined> => ({ step: 2, of: 4, label: "Checking bank files" }));
    render(<Probe load={c.load} progress={progress} />);
    await tick(2900);
    expect(progress).not.toHaveBeenCalled();
    await tick(3200);
    expect(screen.getByText("6 s")).toBeTruthy();
    expect(words()).toBe("Reading your MoneyWiz rows… Step 2 of 4: Checking bank files.");
  });

  it("never invents a step", async () => {
    const c = control<string[]>();
    render(<Probe load={c.load} progress={async () => undefined} />);
    await tick(5000);
    expect(words()).toBe("Reading your MoneyWiz rows…");
    expect(words()).not.toMatch(/step|%/i);
  });

  it("after 20 s says it is slower than usual and offers Cancel, which stops the read", async () => {
    const c = control<string[]>();
    render(<Probe load={c.load} />);
    await tick(19000);
    expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
    await tick(1500);
    expect(words()).toContain("This is slower than usual.");
    await settle(() => fireEvent.click(screen.getByRole("button", { name: "Cancel" })));
    expect(c.calls[0].signal.aborted).toBe(true);
    expect(words()).toBe("Could not read your MoneyWiz rows.");
    expect(screen.getByText("You stopped this read.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
  });

  it("keeps the old content while it refreshes, and says when it was read", async () => {
    const c = control<string[]>();
    render(<Probe load={c.load} />);
    await settle(() => c.calls[0].resolve(["old row"]));
    await settle(() => fireEvent.click(screen.getByRole("button", { name: "again" })));
    await tick(400);
    expect(screen.getByLabelText("rows").textContent).toBe("old row");
    expect(words()).toBe("Read at 18:05, refreshing…");
    expect(document.querySelector(".load-skeleton")).toBeNull();
    await settle(() => c.calls[1].resolve(["new row"]));
    expect(screen.getByLabelText("rows").textContent).toBe("new row");
    expect(words()).toBe("");
  });

  it("fails in one sentence, with Try again", async () => {
    const c = control<string[]>();
    render(<Probe load={c.load} />);
    await tick(500);
    await settle(() => c.calls[0].reject(new Error("MoneyWiz is closed")));
    expect(words()).toBe("Could not read your MoneyWiz rows.");
    expect(screen.getByText("MoneyWiz is closed")).toBeTruthy();
    expect(screen.queryByLabelText("rows")).toBeNull();
    await settle(() => fireEvent.click(screen.getByRole("button", { name: "Try again" })));
    await settle(() => c.calls[1].resolve(["r1"]));
    expect(screen.getByLabelText("rows").textContent).toBe("r1");
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  });

  it("keeps the old content after a failed refresh, labelled with its time", async () => {
    const c = control<string[]>();
    render(<Probe load={c.load} />);
    await settle(() => c.calls[0].resolve(["old row"]));
    await tick(120000);
    await settle(() => fireEvent.click(screen.getByRole("button", { name: "again" })));
    await settle(() => c.calls[1].reject(new Error("offline")));
    expect(screen.getByLabelText("rows").textContent).toBe("old row");
    expect(words()).toBe("Could not read your MoneyWiz rows. Showing what was read at 18:05.");
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
  });

  it("says nothing here yet without a spinner or an error", async () => {
    const c = control<string[]>();
    render(<Probe load={c.load} empty />);
    await settle(() => c.calls[0].resolve([]));
    expect(screen.getByText("No rows yet.")).toBeTruthy();
    expect(words()).toBe("");
    expect(document.querySelector(".load-area")?.getAttribute("aria-busy")).toBe("false");
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  });
});

describe("a read stays honest", () => {
  it("has one status region per read, and its words change at the thresholds, not every second", async () => {
    const c = control<string[]>();
    render(<Probe load={c.load} progress={async () => undefined} />);
    await tick(4000);
    expect(screen.getAllByRole("status")).toHaveLength(1);
    const seen: string[] = [];
    const region = screen.getByRole("status");
    const watch = new MutationObserver(() => seen.push(region.textContent ?? ""));
    watch.observe(region, { childList: true, characterData: true, subtree: true });
    await tick(10000);
    await Promise.resolve();
    expect(seen.length).toBe(0);
    // The seconds sit outside the live region and are hidden from a screen reader.
    expect(screen.getByText("14 s").getAttribute("aria-hidden")).toBe("true");
    watch.disconnect();
  });

  it("drops a late answer for another person", async () => {
    const c = control<string[]>();
    const { rerender } = render(<Probe id="ann" load={c.load} />);
    rerender(<Probe id="ben" load={c.load} />);
    expect(screen.queryByLabelText("rows")).toBeNull();
    await settle(() => c.calls[1].resolve(["ben row"]));
    await settle(() => c.calls[0].resolve(["ann row"]));
    expect(screen.getByLabelText("rows").textContent).toBe("ben row");
    expect(c.calls[0].signal.aborted).toBe(true);
  });

  it("stops its timers and its progress calls when the view is left", async () => {
    const c = control<string[]>();
    const progress = vi.fn(async (): Promise<Step | undefined> => undefined);
    const { unmount } = render(<Probe load={c.load} progress={progress} />);
    await tick(4000);
    const asked = progress.mock.calls.length;
    unmount();
    await tick(60000);
    expect(progress.mock.calls.length).toBe(asked);
    expect(c.calls[0].signal.aborted).toBe(true);
    expect(vi.getTimerCount()).toBe(0);
  });
});

describe("a button that starts work", () => {
  function Button({ work }: { work: () => Promise<unknown> }) {
    const task = useTask();
    return (
      <>
        <TaskButton task={task} busyText="Sending…" onClick={() => void task.run(work, "Sent to MoneyWiz.")}>
          Send now
        </TaskButton>
        <TaskNote task={task} />
      </>
    );
  }

  it("shows its own busy state, blocks a double click, and says when it is done", async () => {
    let finish = () => {};
    const work = vi.fn(
      () =>
        new Promise<void>((r) => {
          finish = r;
        }),
    );
    render(<Button work={work} />);
    const button = screen.getByRole("button", { name: "Send now" });
    await settle(() => {
      fireEvent.click(button);
      fireEvent.click(button);
    });
    expect(work).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("button", { name: "Sending…" }).getAttribute("aria-busy")).toBe("true");
    expect((screen.getByRole("button", { name: "Sending…" }) as HTMLButtonElement).disabled).toBe(true);
    await settle(() => finish());
    expect(screen.getByRole("status").textContent).toBe("Sent to MoneyWiz.");
    expect(screen.getByRole("button", { name: "Send now" })).toBeTruthy();
  });

  it("says what failed", async () => {
    render(<Button work={() => Promise.reject(new Error("MoneyWiz is closed"))} />);
    await settle(() => fireEvent.click(screen.getByRole("button", { name: "Send now" })));
    expect(screen.getByRole("status").textContent).toBe("Failed: MoneyWiz is closed");
  });
});
