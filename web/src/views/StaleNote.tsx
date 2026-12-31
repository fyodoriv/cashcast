import { clock } from "./Weekly";

export type StaleState = "refreshing" | "running" | "failed" | "earlier";

const WHY: Record<StaleState, string> = {
  refreshing: ", refreshing",
  running: ". A check is running",
  failed: ". The latest check failed",
  earlier: ". This is an earlier read",
};

/** Only a running check or read can be waited for. */
const UNTIL: Record<StaleState, string> = {
  refreshing: "the check finishes",
  running: "the check finishes",
  failed: "a new check passes",
  earlier: "a new check passes",
};

/** The one line above data that is not a read of the present inputs. It never covers the data. */
export function StaleNote({ readAt, state }: { readAt?: Date; state: StaleState }) {
  return (
    <p className="banner stale-note" role="note">
      Read at {readAt ? clock(readAt.toISOString()) : "an unknown time"}
      {WHY[state]}. Do not pay, transfer or invest from these numbers until {UNTIL[state]}.
    </p>
  );
}

export function staleState(running: boolean, failed: boolean, reading: boolean): StaleState {
  if (running) return "running";
  if (failed) return "failed";
  return reading ? "refreshing" : "earlier";
}

/** Names the parts of the report on screen whose read failed. */
export function LackingNote({ parts }: { parts: string[] }) {
  if (!parts.length) return null;
  return (
    <p className="banner" role="note">
      Could not read: {parts.join(", ")}.
    </p>
  );
}
