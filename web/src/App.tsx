import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { LoadLine, reading, useRead } from "./LoadStatus";
import { fetchPlan, fetchPlanKept, fetchUsers } from "./api";
import type { Plan, UserSummary } from "./types";
import { useReviewRead } from "./useReviewRead";
import { useSessionRun } from "./useSessionRun";
import { Actions } from "./views/Actions";
import { BankSync } from "./views/BankSync";
import { Categories } from "./views/Categories";
import { Documents } from "./views/Documents";
import { FixCategories } from "./views/FixCategories";
import { Forecast } from "./views/Forecast";
import { Groceries } from "./views/Groceries";
import { MonthlyReview, MonthlySession } from "./views/MonthlyReview";
import { Overview } from "./views/Overview";
import { PlanAhead } from "./views/PlanAhead";
import { HoldingsView, KnowledgeView, PrivacyView, ServicesView } from "./views/Reference";
import { Relocation } from "./views/Relocation";
import { SectionView } from "./views/SectionView";
import { StaleNote, type StaleState, staleState } from "./views/StaleNote";
import { Strategy } from "./views/Strategy";
import { Weekly, useLocalDay } from "./views/Weekly";
import { usePrintOpen } from "./views/reportParts";

export interface View {
  id: string;
  label: string;
  group: "Reviews" | "Plan" | "Records" | "Strategy" | "Reference";
  render: (plan: Plan, go: (id: string) => void, onChanged?: () => void) => ReactNode;
}

const section = (id: string, label: string, ids: string[]): View => ({
  id,
  label,
  group: "Strategy",
  render: (plan) => <SectionView plan={plan} title={label} ids={ids} />,
});

export const VIEWS: View[] = [
  { id: "overview", label: "Home", group: "Reviews", render: (plan, go) => <Overview plan={plan} go={go} /> },
  {
    id: "forecast",
    label: "Forecast",
    group: "Plan",
    render: (plan, _go, onChanged) =>
      onChanged ? <LiveForecast user={plan.user.name} /> : <ForecastWorkspace plan={plan} />,
  },
  { id: "weekly", label: "Weekly report", group: "Reviews", render: (plan) => <Weekly user={plan.user.name} /> },
  section("net", "Net total", ["net_total"]),
  { id: "review", label: "Monthly review", group: "Reviews", render: (plan) => <MonthlyReview plan={plan} /> },
  section("cashback", "Where to pay", ["cashback"]),
  section("credit", "Credit", ["credit"]),
  section("reserve", "Cash & investing", ["reserve", "invest", "invest_plan"]),
  section("tax", "Tax", ["tax"]),
  {
    id: "relocation",
    label: "Relocation",
    group: "Strategy",
    render: (plan) => <Relocation key={plan.user.name} user={plan.user.name} />,
  },
  section("payments", "Payments", ["payments"]),
  section("budget", "Budget", ["budget"]),
  section("alternatives", "Alternatives", ["alternatives", "banking"]),
  {
    id: "banksync",
    label: "Bank sync",
    group: "Records",
    render: (plan, _go, onChanged) => <BankSync onChanged={onChanged} user={plan.user.name} />,
  },
  { id: "groceries", label: "Groceries", group: "Reference", render: (plan) => <Groceries user={plan.user.name} /> },
  { id: "documents", label: "Documents", group: "Records", render: (plan) => <Documents user={plan.user.name} /> },
  {
    id: "categories",
    label: "Categories",
    group: "Records",
    render: (plan, _go, onChanged) => <Categories onChanged={onChanged} user={plan.user.name} />,
  },
  {
    id: "fixcategories",
    label: "Fix categories",
    group: "Records",
    render: (plan, _go, onChanged) => (
      <FixCategories onChanged={onChanged} key={plan.user.name} user={plan.user.name} />
    ),
  },
  { id: "holdings", label: "Holdings", group: "Records", render: (plan) => <HoldingsView plan={plan} /> },
  { id: "services", label: "Services", group: "Reference", render: (plan) => <ServicesView plan={plan} /> },
  { id: "knowledge", label: "Knowledge", group: "Reference", render: (plan) => <KnowledgeView plan={plan} /> },
  { id: "privacy", label: "Privacy", group: "Reference", render: (plan) => <PrivacyView plan={plan} /> },
  { id: "actions", label: "Actions", group: "Reference", render: (plan) => <Actions user={plan.user.name} /> },
];

// Strategy already includes these sections. Keep direct links from reviews and bookmarks.
const STRATEGY_DETAILS = new Set(["net", "reserve", "tax"]);

/** The views in the mobile tab bar; the rest sit behind "More". */
const PRIMARY = new Set(["overview", "weekly", "review", "forecast"]);
/** One-line tab bar labels on a phone; the full label stays the button's name. */
const SHORT: Record<string, string> = { review: "Review", weekly: "Weekly" };

// 24px stroke icons, one per view.
const ICONS: Record<string, string> = {
  net: "M3 20h18M6 16l4-5 4 3 6-8",
  overview: "M3 11l9-7 9 7v9a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z",
  forecast: "M3 17l5-5 4 4 8-8M15 8h5v5",
  weekly: "M5 4h14v16H5zM9 9h6M9 13h6M9 17h3",
  review: "M9 11l2 2 4-4M5 4h14v16H5z",
  cashback: "M3 7h18v10H3zM3 11h18M7 15h3",
  credit: "M12 3a9 9 0 1 0 9 9M12 12l6-6",
  reserve: "M4 10l8-6 8 6M6 10v8M10 10v8M14 10v8M18 10v8M4 20h16",
  tax: "M6 3h9l3 3v15H6zM9 12h6M9 16h6",
  relocation: "M5 10a7 7 0 0 1 14 0c0 5-7 11-7 11S5 15 5 10zM12 8v4M10 10h4",
  payments: "M4 6h16v12H4zM8 10h.01M12 14h4",
  budget: "M12 3v9h9A9 9 0 1 1 12 3z",
  alternatives: "M7 7h10l-3-3M17 17H7l3 3",
  holdings: "M4 20V10M10 20V4M16 20v-8M22 20H2",
  services: "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v3M12 19v3M2 12h3M19 12h3",
  knowledge: "M4 5a2 2 0 0 1 2-2h13v16H6a2 2 0 0 0-2 2zM4 19V5",
  privacy: "M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z",
  documents: "M7 3h7l5 5v13H7zM14 3v5h5M10 13h6M10 17h6",
  categories: "M4 6h7v5H4zM13 13h7v5h-7zM11 8h4v5",
  fixcategories: "M5 12l4 4 10-10M4 20h16",
  actions: "M5 4l14 8-14 8z",
  groceries: "M3 4h2l2.5 11h11L21 7H6.2M9 20h.01M17 20h.01",
  banksync: "M20 8a8 8 0 0 0-14.5-3M4 4v4h4M4 16a8 8 0 0 0 14.5 3M20 20v-4h-4",
  more: "M4 7h16M4 12h16M4 17h16",
};

function Icon({ id }: { id: string }) {
  return (
    <svg
      className="nav-icon"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.8}
      aria-hidden="true"
    >
      <path d={ICONS[id] ?? ICONS.more} strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

// The engine sends root-relative decision links. Both forms use the same return path.
const routeLinks = 'a[href^="#/"], a[href^="/#/"]';

/** A deep link such as #/weekly opens that view; an unknown name falls back to the last view. */
function linkedView(): string | undefined {
  const id = window.location.hash.match(/^#\/([\w-]+)/)?.[1];
  if (id === "plan" || id === "strategy") return "forecast";
  return id && VIEWS.some((v) => v.id === id) ? id : undefined;
}

function storedView(): string {
  try {
    return localStorage.getItem("cashcast-view") ?? "overview";
  } catch {
    return "overview";
  }
}

function ForecastWorkspace({ plan, holdStrategy }: { plan: Plan; holdStrategy?: boolean }) {
  return (
    <>
      <PlanAhead plan={plan}>
        {(form, scenario) => (
          <Forecast plan={plan} scenario={scenario}>
            {form}
          </Forecast>
        )}
      </PlanAhead>
      {holdStrategy ? (
        <h2 id="forecast-strategy" tabIndex={-1}>
          Investment strategy on hold
        </h2>
      ) : (
        <Strategy user={plan.user.name} />
      )}
    </>
  );
}

function LiveForecast({ user }: { user: string }) {
  const today = useLocalDay();
  const run = useSessionRun(user);
  const failed = !!run?.failed.some((stage) => stage === "Forecast" || stage === "Session progress unavailable");
  const read = useReviewRead({ user, today, run, failed, view: "forecast" });
  const busy = read.running || reading(read);
  const { current: plan, weekly, store } = read;
  const passed = (id: string) => {
    const matches = weekly?.status?.checks.filter((check) => check.id === id);
    return matches?.length === 1 && matches[0].state === "pass";
  };
  const good =
    !!plan &&
    plan.user.name === user &&
    !!weekly?.live &&
    weekly.user.name === user &&
    weekly.numbersAsOf === weekly.today &&
    plan.today === weekly.today &&
    passed("forecast-run");
  const holdStrategy = run?.failed.some((stage) => stage.startsWith("Investment ")) || !passed("strategy-run");
  if (good && read.readAt) store.passed = { user, plan, holdStrategy, readAt: read.readAt };
  // Kept copies of different days pass no check together. They still show, marked as earlier,
  // until a matching pair arrives.
  const apart =
    !!plan &&
    !!read.readAt &&
    !!weekly?.live &&
    plan.today !== weekly.today &&
    plan.user.name === user &&
    weekly.user.name === user &&
    passed("forecast-run");
  // A newer read that fails its forecast check never removes the last forecast that passed.
  const shown =
    store.passed?.user === user
      ? store.passed
      : apart
        ? { user, plan, holdStrategy: true, readAt: read.readAt }
        : undefined;
  const fresh = good && read.verified && plan.today === today;
  const refused = !good && !apart && !!weekly && !busy;
  const line = read.error && (
    <LoadLine
      read={{ ...read, data: shown, readAt: shown?.readAt, loading: false, refreshing: false }}
      what="Reading the latest forecast"
      failed="Forecast unavailable."
      minHeight="0"
    />
  );
  const alert = refused && (
    <p role="alert">
      {shown ? "The latest forecast check did not pass." : "Forecast unavailable."}{" "}
      <a className="route-link" href="#/weekly">
        Weekly checks
      </a>
    </p>
  );
  if (!shown) {
    if (alert) return alert;
    if (line) return line;
    if (read.running) return <output>{run?.stage || "Checking forecast…"}</output>;
    return (
      <LoadLine
        read={{ ...read, data: undefined, loading: true, refreshing: false }}
        what="Reading the latest forecast"
        failed="Forecast unavailable."
        minHeight="12rem"
      />
    );
  }
  return (
    <>
      {line}
      {alert}
      {!fresh && (
        <StaleNote readAt={shown.readAt} state={staleState(!!run?.running, failed || !!read.error || refused, busy)} />
      )}
      <ForecastWorkspace key={read.key} plan={shown.plan} holdStrategy={shown.holdStrategy} />
    </>
  );
}

function forecastSection(id: string) {
  return id === "plan" || id === "strategy" ? id : undefined;
}

function linkedSection(hash: string) {
  const [path, query] = hash.split("?");
  return forecastSection(path.slice(2)) ?? forecastSection(new URLSearchParams(query).get("section") ?? "");
}

function focusForecastSection(part: string) {
  const heading = document.getElementById(`forecast-${part}`);
  if (!heading) return false;
  const fold = heading.closest("details");
  if (fold) fold.open = true;
  heading.focus({ preventScroll: true });
  heading.scrollIntoView?.({ block: "start" });
  return true;
}

/** These views read their own report and mark its age themselves. */
const OWN_READ = new Set(["weekly", "review", "forecast"]);

export function Shell({
  plan,
  users,
  user,
  setUser,
  initialView,
  onChanged,
  earlier,
}: {
  /** Set while `plan` is an earlier read, for the pages that show it. */
  earlier?: { state: StaleState; readAt?: Date };
  plan: Plan;
  users: UserSummary[];
  user: string;
  setUser: (u: string) => void;
  initialView?: string;
  onChanged?: () => void;
}) {
  const start = initialView ?? linkedView() ?? storedView();
  const [view, setView] = useState(forecastSection(start) ? "forecast" : start);
  const [section, setSection] = useState(() => forecastSection(start) ?? linkedSection(location.hash));
  const [more, setMore] = useState(false);
  const [back, setBack] = useState<string>();
  const moreButton = useRef<HTMLButtonElement>(null);
  const main = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!more) return;
    const dismiss = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setMore(false);
        moreButton.current?.focus();
      }
    };
    window.addEventListener("keydown", dismiss);
    return () => window.removeEventListener("keydown", dismiss);
  }, [more]);

  usePrintOpen("details.print-detail:not([open]), .print-detail details:not([open])");

  // A link to another view (#/weekly) switches the view without a reload.
  useEffect(() => {
    const onHash = () => {
      const id = linkedView();
      if (!id) return;
      setSection(linkedSection(location.hash));
      setBack(history.state?.fromView);
      setMore(false);
      setView(id);
    };
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);

  // Restore the source control even when a report arrives after navigation.
  useEffect(() => {
    const root = main.current;
    if (!root || root.dataset.view !== view) return;
    const part = view === "forecast" && section && forecastSection(section);
    if (part && !location.hash.startsWith("#/forecast"))
      history.replaceState(history.state, "", `#/forecast?section=${part}`);
    const from = history.state?.returnTo;
    const target = () => {
      if (part && !from) return focusForecastSection(part);
      if (!from) return false;
      const matches = Array.from(root.querySelectorAll<HTMLAnchorElement>(routeLinks)).filter((a) => a.hash === from);
      const link = matches[history.state?.returnIndex ?? 0];
      if (!link) return false;
      for (let fold = link.closest("details"); fold; fold = fold.parentElement?.closest("details") ?? null) {
        fold.open = true;
      }
      link.focus({ preventScroll: true });
      link.scrollIntoView?.({ block: "center" });
      return true;
    };
    if (target()) return;
    root.focus({ preventScroll: true });
    root.scrollIntoView?.({ block: "start" });
    if (!from && !part) return;
    const observer = new MutationObserver(() => {
      if (target()) observer.disconnect();
    });
    observer.observe(root, { childList: true, subtree: true });
    return () => observer.disconnect();
  }, [view, section]);

  const go = useCallback(
    (target: string, url = `#/${target}`, related = true, returnIndex = 0) => {
      const part = forecastSection(target);
      const id = part ? "forecast" : target;
      const destination = part ? `#/forecast?section=${part}` : url;
      // The current page owns filters such as the selected week. A pushState
      // would clear its URL without notifying its hashchange listener.
      if (!related && id === view) {
        setMore(false);
        return;
      }
      setSection(linkedSection(destination));
      const fromView = related ? view : undefined;
      if (location.hash !== destination) {
        history.replaceState(
          { ...history.state, returnTo: related ? destination : undefined, returnIndex },
          "",
          location.hash || `#/${view}`,
        );
        history.pushState({ fromView }, "", destination);
        setBack(fromView);
      }
      setView(id);
      setMore(false);
      try {
        localStorage.setItem("cashcast-view", id);
      } catch {
        /* private mode: the choice is just not remembered */
      }
    },
    [view],
  );

  // Native links still support the keyboard, copying and opening another tab.
  useEffect(() => {
    const root = main.current;
    if (!root) return;
    const follow = (event: MouseEvent) => {
      if (
        event.defaultPrevented ||
        event.button !== 0 ||
        event.metaKey ||
        event.ctrlKey ||
        event.shiftKey ||
        event.altKey
      )
        return;
      const link = (event.target as Element).closest<HTMLAnchorElement>(routeLinks);
      if (!link || link.target) return;
      const id = link.hash.slice(2).split("?")[0];
      if (id === view) {
        // Moving inside Forecast keeps the originating review in history.
        const part = id === "forecast" && linkedSection(link.hash);
        if (part && focusForecastSection(part)) {
          event.preventDefault();
          history.replaceState({ ...history.state, returnTo: undefined }, "", link.hash);
          setSection(part);
        }
        return;
      }
      if (!VIEWS.some((v) => v.id === id)) return;
      event.preventDefault();
      const peers = Array.from(root.querySelectorAll<HTMLAnchorElement>(routeLinks)).filter(
        (a) => a.hash === link.hash,
      );
      go(id, link.hash, true, peers.indexOf(link));
    };
    root.addEventListener("click", follow);
    return () => root.removeEventListener("click", follow);
  }, [go, view]);
  const current = VIEWS.find((v) => v.id === view) ?? VIEWS[0];
  const groups = ["Reviews", "Plan", "Records", "Strategy", "Reference"] as const;
  const origin = VIEWS.find((v) => v.id === back && v.id !== view);
  const overdue = plan.tasks.filter((t) => t.due && t.due < plan.today).length;
  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">
          <span className="brand-mark" aria-hidden="true">
            c
          </span>
          Cashcast
        </div>
        <label className="person">
          <span>Person</span>
          <select value={user} onChange={(e) => setUser(e.target.value)} aria-label="person">
            {users.map((u) => (
              <option key={u.name} value={u.name} disabled={!u.ready}>
                {u.display}
                {u.province ? ` (${u.province})` : " (no profile yet)"}
              </option>
            ))}
          </select>
        </label>
        <nav aria-label="views" className={more ? "open" : undefined}>
          {groups.map((g) => (
            <div key={g} className="nav-group">
              <span className="nav-title">{g}</span>
              {VIEWS.filter((v) => v.group === g && !STRATEGY_DETAILS.has(v.id)).map((v) => (
                <button
                  type="button"
                  key={v.id}
                  className={PRIMARY.has(v.id) ? "primary" : undefined}
                  aria-current={
                    v.id === current.id
                      ? "page"
                      : v.id === "forecast" && STRATEGY_DETAILS.has(current.id)
                        ? "location"
                        : undefined
                  }
                  onClick={() => go(v.id, undefined, false)}
                >
                  <Icon id={v.id} />
                  {SHORT[v.id] ? (
                    <>
                      <span className="label-long">{v.label}</span>
                      <span className="label-short" aria-hidden="true">
                        {SHORT[v.id]}
                      </span>
                    </>
                  ) : (
                    v.label
                  )}
                  {v.id === "forecast" && overdue > 0 && (
                    <span className="nav-badge" aria-hidden="true" title={`${overdue} overdue`}>
                      {overdue}
                    </span>
                  )}
                </button>
              ))}
            </div>
          ))}
          <button
            type="button"
            ref={moreButton}
            className="nav-more"
            aria-expanded={more}
            aria-current={!more && !PRIMARY.has(current.id) ? "location" : undefined}
            onClick={() => setMore(!more)}
          >
            <Icon id="more" />
            {more ? "Close" : "More"}
          </button>
        </nav>
      </aside>
      <main ref={main} tabIndex={-1} data-view={current.id}>
        {origin && (
          <button className="link session-return" type="button" onClick={() => history.back()}>
            Back to {origin.label}
          </button>
        )}
        <h1 className="visually-hidden">Cashcast: {current.label}</h1>
        {earlier && !OWN_READ.has(current.id) && <StaleNote readAt={earlier.readAt} state={earlier.state} />}
        <MonthlySession plan={plan}>{current.render(plan, go, onChanged)}</MonthlySession>
        <footer className="muted">{plan.disclaimer}</footer>
      </main>
    </div>
  );
}

export default function App() {
  const [user, setUser] = useState<string>("");
  const [error, setError] = useState<string>("");
  const usersRead = useRead("users", (signal) => fetchUsers(signal));
  const users = usersRead.data ?? [];
  // A new person drops the old plan, aborts its read and ignores a late answer.
  // Only an owner action asks the engine to drop its caches.
  const changed = useRef(false);
  const planRead = useRead(`plan|${user}`, (signal) => {
    if (!user) return Promise.resolve(undefined);
    const refresh = changed.current || undefined;
    changed.current = false;
    return fetchPlan(user, signal, refresh);
  });
  // The engine's kept plan shows while the first read of this page load runs.
  const keptRead = useRead(`plan-kept|${user}`, (signal) =>
    user ? fetchPlanKept(user, signal) : Promise.resolve(null),
  );
  const kept = keptRead.data?.report.user.name === user ? keptRead.data : undefined;
  // Memoized: a new object on every render would read as a new plan.
  const keptPlan = useMemo(() => kept && { ...kept.report, readAt: kept.kept.readAt }, [kept]);
  const reloadPlan = () => {
    changed.current = true;
    planRead.reload();
  };

  useEffect(() => {
    if (!usersRead.data || user) return;
    const requested = sessionStorage.getItem("cashcast-person");
    const first = usersRead.data.find((u) => u.ready && (!requested || requested === u.name));
    if (first) setUser(first.name);
    else if (requested) setError("The selected profile is unavailable. Reopen Cashcast for this person.");
    else setError("No person has a profile yet. Run: bin/cashcast users add NAME --province XX");
  }, [usersRead.data, user]);

  if (error)
    return (
      <p className="banner" role="alert">
        {error}
      </p>
    );
  const plan = planRead.data ?? keptPlan;
  const planLine = {
    ...planRead,
    data: plan,
    readAt: planRead.data?.readAt
      ? new Date(planRead.data.readAt)
      : (planRead.readAt ?? (kept ? new Date(kept.kept.readAt) : undefined)),
    loading: false,
    refreshing: reading(planRead),
  };
  const earlier =
    plan && (!planRead.data || planRead.error)
      ? { state: staleState(false, !!planRead.error, reading(planRead)), readAt: planLine.readAt }
      : undefined;
  if (!plan) {
    if (!user) {
      return (
        <LoadLine
          read={usersRead}
          what="Looking for the people with a profile"
          failed="Could not list the people with a profile."
          minHeight="24rem"
        />
      );
    }
    return <LoadLine read={planRead} what="Reading your plan" failed="Could not read your plan." minHeight="24rem" />;
  }
  return (
    <>
      {planRead.error || reading(planRead) ? (
        <LoadLine read={planLine} what="Reading your plan" failed="Could not refresh your plan." minHeight="0" />
      ) : null}
      <Shell
        key={user}
        onChanged={reloadPlan}
        plan={plan}
        earlier={earlier}
        users={users}
        user={user}
        setUser={(name) => {
          if (sessionStorage.getItem("cashcast-person")) sessionStorage.setItem("cashcast-person", name);
          setUser(name);
        }}
      />
    </>
  );
}
