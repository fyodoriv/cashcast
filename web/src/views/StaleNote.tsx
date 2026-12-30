import { clock } from "./Weekly";

export type StaleState = "refreshing" | "running" | "failed" | "earlier";

const WHY: Record<StaleState, string> = {
  refreshing: ", refreshing",
  running: ". A check is running",
  failed: ". The latest check failed",
  earlier: ". This is an earlier read",
};

/** The one line above data that is not a read of the present inputs. It never covers the data. */
export function StaleNote({ readAt, state }: { readAt?: Date; state: StaleState }) {
  return (
    <p className="banner stale-note" role="note">
      Read at {readAt ? clock(readAt.toISOString()) : "an unknown time"}
      {WHY[state]}. Do not pay, transfer or invest from these numbers until the check finishes.
    </p>
  );
}

export function staleState(running: boolean, failed: boolean, reading: boolean): StaleState {
  if (running) return "running";
  if (failed) return "failed";
  return reading ? "refreshing" : "earlier";
}
