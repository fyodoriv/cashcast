import { createContext, useContext, useRef } from "react";
import { useRead } from "./LoadStatus";
import { fetchPlan, fetchPlanKept, fetchWeekly, fetchWeeklyKept } from "./api";
import type { Plan, Weekly, WeeklyKept } from "./types";
import type { SessionRun } from "./useSessionRun";

interface Snapshot {
  version: string;
  readAt: Date;
  weekly: Weekly;
  current?: Plan;
}

// The last reads of one mounted shell, by person and week. The shell is keyed by person, so
// a user switch drops them. Never write financial data to browser storage: what survives a
// reload is the engine's own kept copy in the person's private data folder.
export interface ReviewStore {
  version: number;
  entries: Map<string, Snapshot>;
  /** The last forecast that passed its checks, kept while a newer one does not. */
  passed?: { user: string; plan: Plan; holdStrategy: boolean; readAt: Date };
}
export const reviewStore = (version = 0): ReviewStore => ({ version, entries: new Map() });
export const ReviewCache = createContext<ReviewStore | null>(null);

/** The parts whose read failed. The engine names them: a `moneywiz.error` alone can mean no MoneyWiz. */
export const failedParts = (w: Weekly) => w.incomplete ?? [];

interface ReviewSource {
  user: string;
  today: string;
  week?: string;
  run?: SessionRun | null;
  failed: boolean;
  view: "weekly" | "monthly" | "forecast";
  load?: typeof fetchWeekly;
  loadKept?: (user: string, week?: string, signal?: AbortSignal) => Promise<WeeklyKept | null>;
}

/**
 * The weekly report (and the plan) for a review view. What was read before stays on screen
 * while a run, a new revision or a failure happens: only a newer read replaces it. Before
 * the first read of this page load, the engine's kept copy shows.
 */
export function useReviewRead({ user, today, week, run, failed, view, load, loadKept }: ReviewSource) {
  const needsPlan = view !== "weekly";
  const shared = useContext(ReviewCache);
  const local = useRef<ReviewStore>(reviewStore());
  const store = shared ?? local.current;
  const force = useRef(false);
  const running = run === null || !!run?.running;
  const key = JSON.stringify([user, week]);
  const version = JSON.stringify([store.version, today, running, failed, run?.generation, run?.revision]);
  const read = useRead(
    key,
    async (signal): Promise<Snapshot | undefined> => {
      const prior = store.entries.get(key);
      // Nothing new is read before the first session poll or during a run.
      if (running || (needsPlan && failed)) return prior;
      const same = !force.current && !!run?.revision && prior?.version === version ? prior : undefined;
      if (same && (!needsPlan || same.current)) return same;
      const refresh = force.current || undefined;
      force.current = false;
      // After a failed read the earlier report stays, but no view takes it as current.
      const failedRead = (e: unknown): never => {
        if (prior && !signal.aborted) store.entries.set(key, { ...prior, version: "" });
        throw e;
      };
      const [weekly, current] = await Promise.all([
        // A view that only lacks the plan does not read the weekly report a second time.
        same?.weekly ?? (load ?? fetchWeekly)(user, week, refresh, signal),
        needsPlan ? fetchPlan(user, signal, refresh) : undefined,
      ]).catch(failedRead);
      if (weekly.user.name !== user || (current && current.user.name !== user))
        failedRead(new Error("The report does not match the selected person."));
      // A report with a failed part never replaces a complete one: on screen, or the engine's
      // kept copy after a reload. With no complete copy the incomplete one shows.
      const lacking = failedParts(weekly);
      if (lacking.length) {
        let good = prior && !failedParts(prior.weekly).length ? prior : undefined;
        if (!good && !week) {
          const copy = await (loadKept ?? fetchWeeklyKept)(user, undefined, signal).catch(() => null);
          if (copy?.kept.complete && copy.report.user.name === user)
            good = {
              version: "",
              weekly: copy.report,
              current: current ?? prior?.current,
              readAt: new Date(copy.kept.readAt),
            };
        }
        if (good) {
          if (!signal.aborted) store.entries.set(key, { ...good, version: "" });
          const broken = lacking.includes("MoneyWiz") && weekly.moneywiz?.error;
          throw new Error(broken ? `MoneyWiz could not be read: ${broken}` : `Could not read: ${lacking.join(", ")}.`);
        }
      }
      const readAt = same?.readAt ?? (weekly.readAt ? new Date(weekly.readAt) : new Date());
      const next = { version, weekly, current, readAt };
      if (!signal.aborted) store.entries.set(key, next);
      return next;
    },
    { route: "/api/weekly", version },
  );
  const entry = store.entries.get(key);
  // An archive week has no kept live copy: an old copy of it would read as that week's record.
  const keptRead = useRead(`kept|${key}`, async (signal) => {
    if (week || store.entries.has(key)) return null;
    const [weekly, plan] = await Promise.all([
      (loadKept ?? fetchWeeklyKept)(user, undefined, signal),
      needsPlan ? fetchPlanKept(user, signal) : null,
    ]);
    return { weekly, plan };
  });
  const kept = entry ? undefined : keptRead.data?.weekly;
  const keptWeekly = kept?.report.user.name === user ? kept : undefined;
  const keptPlan = entry ? undefined : keptRead.data?.plan;
  return {
    ...read,
    key,
    running,
    weekly: entry?.weekly ?? keptWeekly?.report,
    current: entry?.current ?? (keptPlan?.report.user.name === user ? keptPlan.report : undefined),
    readAt: entry ? entry.readAt : keptWeekly ? new Date(keptWeekly.kept.readAt) : undefined,
    /** True only for a read of the present inputs: kept or earlier data never is. */
    verified: entry?.version === version && !running && !failed && !read.error,
    store,
    reload: () => {
      force.current = true;
      // The owner asked for a newer read: the one on screen is earlier data until it arrives.
      const shown = store.entries.get(key);
      if (shown) store.entries.set(key, { ...shown, version: "" });
      read.reload();
    },
  };
}
