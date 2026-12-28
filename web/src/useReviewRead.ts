import { createContext, useContext, useRef } from "react";
import { useRead } from "./LoadStatus";
import { fetchPlan, fetchWeekly } from "./api";
import type { Plan, Weekly } from "./types";
import type { SessionRun } from "./useSessionRun";

interface Snapshot {
  key: string;
  readAt: Date;
  weekly: Weekly;
  current?: Plan;
}

// One completed live read per mounted shell plan. Never write financial data
// to browser storage. A replaced plan drops the entry, including on user change.
export interface ReviewStore {
  version: number;
  entry?: Snapshot;
}
export const ReviewCache = createContext<ReviewStore | null>(null);

interface ReviewSource {
  user: string;
  today: string;
  week?: string;
  run?: SessionRun | null;
  failed: boolean;
  view: "weekly" | "monthly" | "forecast";
  load?: typeof fetchWeekly;
}

export function useReviewRead({ user, today, week, run, failed, view, load = fetchWeekly }: ReviewSource) {
  const needsPlan = view !== "weekly";
  const shared = useContext(ReviewCache);
  const local = useRef<ReviewStore>({ version: 0 });
  const store = shared ?? local.current;
  const force = useRef(false);
  const running = run === null || !!run?.running;
  const key = JSON.stringify([store.version, user, today, week, running, failed, run?.generation, run?.revision]);
  const reusable = !week && !running && !failed && !!run?.revision;
  const read = useRead(
    key,
    async (signal): Promise<Snapshot | undefined> => {
      // The first session poll validates the revision. Until then, do not
      // expose or discard an entry from an earlier visit to this route.
      if (run === null) return;
      const prior = reusable && !force.current && store.entry?.key === key ? store.entry : undefined;
      if (!prior) store.entry = undefined;
      if (running || (needsPlan && failed)) return;
      if (prior && (!needsPlan || prior.current)) return prior;
      const refresh = force.current || (!week && !!(run?.generation || run?.revision));
      force.current = false;
      const [weekly, current] = await Promise.all([
        prior?.weekly ?? load(user, week, refresh || undefined, signal),
        prior?.current ?? (needsPlan ? fetchPlan(user, signal) : undefined),
      ]);
      const result = { key, weekly, current, readAt: prior?.weekly ? prior.readAt : new Date() };
      if (
        reusable &&
        !signal.aborted &&
        weekly?.live &&
        weekly.user.name === user &&
        weekly.today === today &&
        weekly.numbersAsOf === today &&
        (!needsPlan || (current?.user.name === user && current.today === today))
      ) {
        store.entry = result;
      }
      return result;
    },
    { route: "/api/weekly" },
  );
  return {
    ...read,
    key,
    running,
    cached: reusable && store.entry?.key === key && !!store.entry.weekly,
    reload: () => {
      store.entry = undefined;
      force.current = true;
      read.reload();
    },
  };
}
