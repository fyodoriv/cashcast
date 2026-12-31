import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { LoadLine, reading, stepText } from "../LoadStatus";
import { TableWrap } from "../TableWrap";
import { fetchWeekly, fetchWeeklyKept, fetchWeeklyText } from "../api";
import { dateLabel, dayLabel, friendlyDates } from "../format";
import type { PaymentDecision, SyncStatus, Weekly as WeeklyData, WeeklyText } from "../types";
import { failedParts, useReviewRead } from "../useReviewRead";
import { type SessionRun, useSessionRun } from "../useSessionRun";
import { AccountChecks } from "./AccountChecks";
import { type SessionStep, SessionTimeline } from "./SessionTimeline";
import { LackingNote, StaleNote, type StaleState, staleState } from "./StaleNote";
import { AutomaticChecks } from "./WeeklyAnswers";
import { WeeklyToday } from "./WeeklyToday";
import { bankHistory, knownReview, monthlyProgress } from "./monthlyProgress";
import { Block, Lines, ReportButton, SectionNav, jumpToSection, usePrintOpen } from "./reportParts";
import {
  BudgetsSection,
  CardsSection,
  CheckedSection,
  ForecastSection,
  InvestingSection,
  MoneyWizSection,
  OpenItemsSection,
  TransfersSection,
} from "./weekly/data";
import { InvestmentWarnings, VerifiedAccounts, verified } from "./weekly/data/InvestingSection";
import { KeptAt } from "./weekly/data/parts";
import { ActionsList, ShortList, withoutActions } from "./weekly/top/ActionsList";
import { StatusTop } from "./weekly/top/StatusTop";

export interface WeeklyApi {
  load: (user: string, week?: string, refresh?: boolean, signal?: AbortSignal) => Promise<WeeklyData>;
  /** Use only the list of weeks to keep the archive picker available during a read. */
  text?: (user: string, week?: string) => Promise<WeeklyText>;
  /** The engine's kept copy of the last good report, shown before the first read ends. */
  kept?: typeof fetchWeeklyKept;
}

const realApi: WeeklyApi = { load: fetchWeekly, text: fetchWeeklyText, kept: fetchWeeklyKept };
const noKept = async () => null;

/**
 * "14:02" in the reader's zone, from an ISO time. A read from another day also
 * shows the date ("20 Dec, 14:02"), and the year when it is not this year.
 */
export function clock(iso: string, now: Date = new Date()): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "an unknown time";
  const time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  if (d.toDateString() === now.toDateString()) return time;
  const day = d.toLocaleDateString([], {
    day: "numeric",
    month: "short",
    ...(d.getFullYear() === now.getFullYear() ? {} : { year: "numeric" }),
  });
  return `${day}, ${time}`;
}

const SECTIONS = [
  { id: "payments", group: "Weekly checks", label: "Payments" },
  { id: "status", group: "Weekly checks", label: "Sync status", shortcut: true },
  { id: "today", group: "Weekly checks", label: "Today", shortcut: true },
  { id: "open", group: "Weekly checks", label: "Open items", shortcut: true },
  { id: "transfers", group: "Weekly checks", label: "Transfers" },
  { id: "rest", group: "Weekly checks", label: "This week" },
  { id: "forecast", group: "Planning", label: "Forecast", shortcut: true },
  { id: "invest", group: "Planning", label: "Investing", shortcut: true },
  { id: "moneywiz", group: "Records", label: "MoneyWiz" },
  { id: "budgets", group: "Records", label: "Budgets" },
  { id: "cards", group: "Records", label: "Cards" },
  { id: "changed", group: "Review history", label: "Changes" },
  { id: "improvements", group: "Review history", label: "Improvements" },
  { id: "checked", group: "Review history", label: "Checked" },
];

function weeklyParams() {
  const [route, query] = location.hash.split("?", 2);
  return new URLSearchParams(route === "#/weekly" ? query : "");
}

function linkedWeek() {
  const week = weeklyParams().get("week");
  if (!week || !/^\d{4}-\d{2}-\d{2}$/.test(week)) return undefined;
  const date = new Date(week);
  return Number.isFinite(date.valueOf()) && date.toISOString().startsWith(week) ? week : undefined;
}

/** Link to a past week. Leave the date out for the latest weekly read. */
function useWeek() {
  const [week, setWeek] = useState(linkedWeek);
  useEffect(() => {
    const update = () => setWeek(linkedWeek());
    window.addEventListener("hashchange", update);
    return () => window.removeEventListener("hashchange", update);
  }, []);
  const select = (value?: string) => {
    const params = weeklyParams();
    if (value) params.set("week", value);
    else params.delete("week");
    location.hash = `#/weekly${params.size ? `?${params}` : ""}`;
    setWeek(value);
  };
  return [week, select] as const;
}

const EMPTY = {
  today: "Today has no note yet. The weekly review adds today’s steps.",
  rest: "Rest of this week has no note yet. The weekly review adds upcoming steps.",
  changed: "What changed has no note yet. The weekly review compares the two weeks.",
  improvements: "The weekly review has no fixes to list yet.",
  checked: "The weekly review has no checks to list yet.",
};

/** The first block: the glance header, the open checks as cards, then the passed checks by group. */
export function StatusBlock({
  status,
  readOn,
  today,
  keptAt,
}: { status: SyncStatus; readOn?: string; today?: string; keptAt?: string }) {
  return <StatusTop status={status} readOn={readOn} today={today} keptNote={keptAt ? clock(keptAt) : undefined} />;
}

export const syncStage = "Reminders and calendar";

/** The Apple sync preview can have pending changes even after a successful report read. */
export function sessionFailures(run?: SessionRun | null) {
  return run?.failed.filter((label) => label !== syncStage) ?? [];
}

/** Payment instructions need a complete, dated read. A single unresolved decision holds the whole list. */
export function paymentReady(data: WeeklyData): boolean {
  const { today, status, actions, transfers } = data;
  const rows = actions.payments;
  if (
    !data.live ||
    data.numbersAsOf !== today ||
    !status?.overall.finished ||
    !status.checks.length ||
    status.checks.some((check) => check.state !== "pass") ||
    !transfers ||
    transfers.error ||
    transfers.notRead ||
    transfers.holds?.length ||
    transfers.caveat ||
    !rows?.length
  )
    return false;
  const cards = status.checks.some((c) => c.id === "card-sign" && c.measuredOn === today);
  return rows.every(
    (row) =>
      row.asOf === today &&
      (row.status === "Covered" ||
        row.status === "No action" ||
        row.status === "Transfer" ||
        (row.status === "Pay" && cards)),
  );
}

export function Weekly({ user, api = realApi }: { user: string; api?: WeeklyApi }) {
  const [week, setWeek] = useWeek();
  const run = useSessionRun(api === realApi ? user : undefined);
  const today = useLocalDay();
  const read = useReviewRead({
    user,
    today,
    week,
    run,
    view: "weekly",
    failed: !!sessionFailures(run).length,
    load: api.load,
    loadKept: api.kept ?? noKept,
  });
  const { running, readAt } = read;
  const busy = running || reading(read);
  const data = read.weekly;
  const [history, setHistory] = useState<{ user: string; weeks: string[] }>();
  const [parts, setParts] = useState<{ user: string; week?: string; notes: WeeklyText["notes"] }>();
  const weeks = data?.weeks ?? (history?.user === user ? history.weeks : []);
  usePrintOpen();
  useLayoutEffect(() => {
    if (data) setHistory({ user, weeks: data.weeks });
  }, [user, data]);
  // The text parts need no slow read: they show while a first-ever report loads.
  const unread = !data;
  useEffect(() => {
    if (!unread || !api.text) return;
    let live = true;
    api
      .text(user, week)
      .then(({ weeks, notes }) => {
        if (!live) return;
        setHistory({ user, weeks });
        if (notes) setParts({ user, week, notes });
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [api, user, week, unread]);
  const notes = !data && parts?.user === user && parts.week === week ? parts.notes : undefined;
  // A report of another day is earlier data, also when it was read a moment ago.
  const stale =
    data?.live && (!read.verified || data.today !== today)
      ? staleState(!!run?.running, !!read.error || !!sessionFailures(run).length, busy)
      : undefined;

  return (
    <section className="report">
      <div className="page-head">
        <h2>Weekly report</h2>
        <div className="report-tools">
          {weeks.length > 1 && (
            <label className="report-week">
              <span>Week</span>
              <select
                value={week ?? data?.week ?? weeks[0]}
                onChange={(e) => setWeek(e.target.value === weeks[0] ? undefined : e.target.value)}
                aria-label="week"
              >
                {weeks.map((w) => (
                  <option key={w} value={w}>
                    {dateLabel(w)}
                    {w === weeks[0] ? " (latest)" : ""}
                  </option>
                ))}
              </select>
            </label>
          )}
          {!running && busy && read.phase >= 3 && <ReportButton onClick={read.cancel}>Cancel</ReportButton>}
          {!busy && <ReportButton onClick={read.reload}>Refresh</ReportButton>}
          {data && <ReportButton onClick={() => window.print()}>Print or save as PDF</ReportButton>}
        </div>
      </div>
      {read.error && (
        <LoadLine
          read={{ ...read, data, loading: false, refreshing: false }}
          what="Reading this week’s report"
          failed="Could not read this week’s report."
          minHeight="0"
        />
      )}
      {stale && <StaleNote readAt={readAt} state={stale} />}
      {data?.live && <LackingNote parts={failedParts(data)} />}
      {data && !data.live ? (
        <>
          <p className="lead">
            Saved week of {dateLabel(data.week)}. Live numbers are not kept for past weeks. These notes reflect the plan
            at the time.
          </p>
          <PastBody data={data} />
        </>
      ) : (
        <WeeklyProgress
          key={read.key}
          knownMonthly={!read.current || knownReview(read.current)}
          data={data}
          stale={stale}
          run={run}
          busy={busy}
          step={read.phase >= 2 && read.step ? stepText(read.step) : undefined}
          today={today}
          readAt={readAt}
        />
      )}
      {notes && (
        <Block id="notes" title="Your notes for this week">
          <Lines items={[...notes.today, ...notes.restOfWeek]} empty={EMPTY.today} />
        </Block>
      )}
    </section>
  );
}

function WeeklyProgress({
  data,
  stale,
  knownMonthly,
  run,
  busy,
  step,
  today,
  readAt,
}: {
  data?: WeeklyData;
  /** Set when the data is not a read of the present inputs. */
  stale?: StaleState;
  knownMonthly: boolean;
  run?: SessionRun | null;
  busy: boolean;
  step?: string;
  today: string;
  readAt?: Date;
}) {
  // `current` is the report as of its own read; `fresh` says that read is from today.
  const current = data && data.numbersAsOf === data.today ? data : undefined;
  const fresh = !!current && current.today === today;
  const failures = sessionFailures(run);
  const lacking = current ? failedParts(current) : [];
  const openChecks = current?.status?.checks.filter((check) => check.state !== "pass") ?? [];
  const sync = current?.status?.checks.find((c) => c.id === "reminders-sync");
  const syncPending = sync ? sync.state !== "pass" : run?.failed.includes(syncStage);
  // The payment list of a read stays on screen; `ready` says it can be acted on now.
  const listed = !!current && paymentReady(current) && !current.actions.stale && current.actions.asOf === current.today;
  const ready = listed && fresh && !failures.length && !syncPending;
  const now = ready && !stale;
  const waiting = busy && !current;
  // An earlier read stays on screen, but no step counts it as done.
  const sure = !stale;
  const summary = current?.status?.overall;
  const checksDone = !!summary?.finished && !!current?.status?.checks.length && !openChecks.length && !syncPending;
  const coverage = bankHistory(current);
  const monthly = current && monthlyProgress(current, ready);
  const holds = current?.actions.payments?.filter((r) => r.status === "Check" || r.status === "Hold").length ?? 0;
  const decisions = openChecks.filter((c) => c.id === "category-decisions" || c.id === "data-check-items");
  const available = decisions.filter((c) => c.state === "open" && c.measuredOn === today);
  const questionsKnown = !!current?.status?.checks.length && available.length === decisions.length;
  const categories = available.some((c) => c.id === "category-decisions" && Number(c.value) > 0);
  const pairs = available.some(
    (c) => c.id === "data-check-items" && c.items?.some((item) => item.kind === "transfer-pair"),
  );
  const hasDecisions = categories || pairs;
  const [panel, setPanel] = useState<"questions" | "automatic" | "checks" | "run" | "evidence">();
  // Returning from a decision reopens the source of the link for Shell's focus restoration.
  const restore = useRef(history.state?.returnTo?.split("?")[0] === "#/fixcategories");
  const target = useRef<HTMLElement>(null);
  const openAutomatic = () => setPanel("automatic");
  useLayoutEffect(() => {
    if (!current && !run?.running) {
      setPanel(undefined);
      return;
    }
    if (current && restore.current) {
      restore.current = false;
      if (hasDecisions) setPanel("questions");
      return;
    }
    if (panel) {
      target.current?.focus({ preventScroll: true });
      target.current?.scrollIntoView?.({ block: "center" });
    }
  }, [panel, current, hasDecisions, run?.running]);
  const detail = run?.running
    ? run.stage || "Reading records…"
    : busy
      ? step || (data ? "Refreshing report…" : "Loading report…")
      : !fresh
        ? data
          ? "Review date has passed."
          : "Report unavailable."
        : summary?.total
          ? `${summary.passed} of ${summary.total} checks passed · ${summary.total - summary.passed} open`
          : "Account checks unavailable.";
  const failedCheck = (id: string) => current?.status?.checks.some((c) => c.id === id && c.state !== "pass");
  const forecast =
    fresh &&
    !!current?.forecast.rows.length &&
    !!current.forecast.low &&
    !failures.includes("Forecast") &&
    !failedCheck("forecast-run");
  // What the report's own read proved, by its own date: an earlier read keeps it, with its time.
  const proven =
    !!current?.fiveDay.rows.length &&
    current.fiveDay.allVerified &&
    current.fiveDay.rows.every((row) => verified(row, current.today)) &&
    !current.holds.length &&
    !failedCheck("strategy-run");
  const earlier = stale || !fresh ? readAt : undefined;
  const evidence =
    proven &&
    fresh &&
    current.fiveDay.rows.every((row) => verified(row, today)) &&
    !failures.some(
      (label) => label === "Investment holdings" || label === "Investment options" || label === "Investment strategy",
    );
  const steps: SessionStep[] = [
    {
      label: "Report data",
      state: busy ? "running" : fresh && !stale && !failures.length && !lacking.length ? "done" : "blocked",
      hint:
        run?.running && run.done.length
          ? `${run.done.length} ${run.done.length === 1 ? "step" : "steps"} complete`
          : failures.length || lacking.length
            ? "Some reads failed"
            : current && readAt
              ? `Read at ${clock(readAt.toISOString())}`
              : undefined,
      onOpen: current ? () => setPanel("run") : undefined,
    },
    {
      label: "Account checks",
      state: waiting ? "remaining" : sure && fresh && checksDone ? "done" : hasDecisions ? "input" : "blocked",
      onOpen: current?.status ? () => setPanel("checks") : undefined,
      hint: current && syncPending ? "Automatic sync unverified" : undefined,
    },
    {
      label: "Questions",
      state: waiting ? "remaining" : hasDecisions ? "input" : sure && questionsKnown ? "done" : "blocked",
      onOpen: current ? () => setPanel("questions") : undefined,
    },
    {
      label: "Payment checks",
      state: waiting ? "remaining" : sure && ready ? "done" : "blocked",
      onOpen: current ? openAutomatic : undefined,
      hint: holds ? `${holds} automatic check${holds === 1 ? "" : "s"} on hold` : undefined,
    },
    {
      label: "Cash forecast",
      state: waiting ? "remaining" : sure && forecast ? "done" : "blocked",
      href: forecast ? "#/forecast" : undefined,
    },
    {
      label: "Investment strategy",
      state: waiting ? "remaining" : sure && evidence ? "done" : "blocked",
      href: evidence ? "#/forecast?section=strategy" : undefined,
      onOpen: current && !evidence ? () => setPanel("evidence") : undefined,
      hint: current && !evidence ? "Account dates and holds" : undefined,
    },
    {
      label: "Monthly review",
      state: waiting
        ? "remaining"
        : !current || !sure || !ready || !coverage.complete || !knownMonthly
          ? "blocked"
          : monthly?.complete
            ? "done"
            : monthly?.decisions.length
              ? "input"
              : "blocked",
      hint: current && !coverage.complete ? "Bank history is incomplete." : monthly?.summary,
      href: current ? "#/review" : undefined,
    },
    {
      label: "After the review",
      state: ready ? "remaining" : "blocked",
      onOpen: now ? () => jumpToSection("today") : undefined,
    },
  ];
  return (
    <>
      {current?.cardReviews?.length ? (
        <WeeklyToday
          cards={current.cardReviews}
          today={today}
          categories={categories}
          pairs={pairs}
          ready={now}
          onChecks={openAutomatic}
        />
      ) : null}
      <SessionTimeline label="Weekly progress" detail={detail} steps={steps} />
      {panel && current && (
        <section className="panel weekly-detail" ref={target} aria-label="Review details" tabIndex={-1}>
          <ReportButton onClick={() => setPanel(undefined)}>Close</ReportButton>
          {panel === "questions" ? (
            <>
              <h3>Transaction decisions</h3>
              {categories && (
                <a className="route-link" href="#/fixcategories">
                  Fix categories
                </a>
              )}
              {pairs && (
                <a className="route-link" href="#/fixcategories?group=transfers-to-check">
                  Review transfers
                </a>
              )}
              {!hasDecisions && (
                <p>{questionsKnown ? "No transaction decisions left." : "Transaction checks unavailable."}</p>
              )}
            </>
          ) : panel === "automatic" ? (
            <AutomaticChecks data={current} />
          ) : panel === "evidence" ? (
            <>
              <h3>Investment checks</h3>
              <InvestmentWarnings data={current} />
              <KeptAt.Provider value={earlier ? clock(earlier.toISOString()) : null}>
                <VerifiedAccounts data={current} />
              </KeptAt.Provider>
            </>
          ) : panel === "checks" && current.status ? (
            <AccountChecks status={current.status} onAutomatic={openAutomatic} />
          ) : (
            <>
              <h3>Report data</h3>
              {current && <p>Read on {dateLabel(current.numbersAsOf)}</p>}
              {[...new Set(failures)].map((label) => (
                <p key={label}>{label} · Incomplete</p>
              ))}
              {[...new Set(run?.done)].map((label) => (
                <p key={label}>{label} · Done</p>
              ))}
            </>
          )}
        </section>
      )}
      {listed && current && (
        <Body data={current} today={today} keptAt={earlier} investmentReady={earlier ? proven : evidence} />
      )}
    </>
  );
}

/** A past week: its notes and the numbers stored when its run started. No live numbers. */
function PastBody({ data }: { data: WeeklyData }) {
  const n = data.notes;
  const base = data.pastBaseline;
  const week = dateLabel(data.week);
  const notes = [
    { id: "today", label: "Initial plan", items: n.today, shortcut: true },
    { id: "rest", label: "Later steps", items: n.restOfWeek },
    { id: "changed", label: "Changes", items: n.changed },
    { id: "improvements", label: "Improvements", items: n.improvements },
    { id: "checked", label: "Review checks", items: n.checked },
  ];
  return (
    <>
      <SectionNav items={[{ id: "status", label: "Week start", shortcut: true }, ...notes]} />
      <Block id="status" title="Numbers stored when that week started">
        {base ? (
          <>
            <p className="muted">Read on {dayLabel(base.takenOn)}.</p>
            <TableWrap>
              <table>
                <thead>
                  <tr>
                    <th scope="col">Check</th>
                    <th scope="col">Value</th>
                  </tr>
                </thead>
                <tbody>
                  {base.rows.map((r) => (
                    <tr key={r.id}>
                      <td>{r.label}</td>
                      <td>{friendlyDates(r.value)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </TableWrap>
          </>
        ) : (
          <p className="muted">No numbers were stored for this week.</p>
        )}
      </Block>
      {notes.map(({ id, label, items }) => (
        <Block key={id} id={id} title={id === "today" || id === "rest" ? `${label} · week of ${week}` : label}>
          <Lines items={items} empty="No notes were saved for this section." />
        </Block>
      ))}
    </>
  );
}

export function localDay() {
  const now = new Date();
  return [now.getFullYear(), String(now.getMonth() + 1).padStart(2, "0"), String(now.getDate()).padStart(2, "0")].join(
    "-",
  );
}

function PaymentGroup({ label, rows }: { label: string; rows: PaymentDecision[] }) {
  if (!rows.length) return null;
  return (
    <>
      <h4>{label}</h4>
      <ul aria-label={label}>
        {rows.map((r) => (
          <li key={r.subject}>
            <strong>
              {r.status} · {r.subject}
            </strong>
            <span>{friendlyDates(r.next)}</span>
            <small className="muted">
              {r.asOf ? dayLabel(r.asOf) : "Date unknown"} · {friendlyDates(r.evidence)}
            </small>
          </li>
        ))}
      </ul>
    </>
  );
}

export function useLocalDay() {
  const [today, setToday] = useState(localDay);
  useEffect(() => {
    const update = () => setToday(localDay());
    const timer = setInterval(update, 30000);
    window.addEventListener("focus", update);
    document.addEventListener("visibilitychange", update);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", update);
      document.removeEventListener("visibilitychange", update);
    };
  }, []);
  return today;
}

function PaymentDecisions({ report, keptAt }: { report: WeeklyData; keptAt?: Date }) {
  const rows = report.actions.payments ?? [];
  const ready = rows.filter((r) => r.status === "Pay" || r.status === "Transfer");
  const covered = rows.filter((r) => r.status === "No action" || r.status === "Covered");
  return (
    <Block id="payments" title="Payments">
      <div className="money-now">
        <p className="muted">
          {keptAt ? `As read on ${dateLabel(report.today)}. Check again first.` : dateLabel(report.today)} · Only you
          can send money.
        </p>
        <PaymentGroup label={keptAt ? `Listed at ${clock(keptAt.toISOString())}` : "Do now"} rows={ready} />
        <PaymentGroup label="No manual step" rows={covered} />
      </div>
    </Block>
  );
}

const isToday = (when: string) => /today/i.test(when);
const notToday = (when: string) => !isToday(when);

function Body({
  data,
  today: day,
  keptAt,
  investmentReady,
}: { data: WeeklyData; today: string; keptAt?: Date; investmentReady: boolean }) {
  const { notes, actions } = data;
  const today = withoutActions(notes.today, actions, isToday);
  const rest = withoutActions(notes.restOfWeek, actions, notToday);
  return (
    // Every section of an earlier read names the time of its numbers.
    <KeptAt.Provider value={keptAt ? clock(keptAt.toISOString()) : null}>
      <>
        <SectionNav items={SECTIONS} />
        <PaymentDecisions report={data} keptAt={keptAt} />
        {data.status && (
          <StatusBlock status={data.status} readOn={data.numbersAsOf} today={day} keptAt={keptAt?.toISOString()} />
        )}
        <Block id="today" title={keptAt ? `As read on ${dateLabel(data.today)}` : "Today"}>
          <InvestmentWarnings data={data} />
          {investmentReady && <ActionsList block={actions} only={isToday} />}
          {(today.length > 0 || !actions.rows.some((row) => isToday(row.when))) && (
            <Lines items={today} empty={EMPTY.today} />
          )}
        </Block>
        <OpenItemsSection data={data} />
        <TransfersSection data={data} />
        <Block id="rest" title="Rest of this week">
          {investmentReady && actions.rows.some((row) => notToday(row.when)) && (
            <ActionsList block={actions} only={notToday} />
          )}
          {(rest.length > 0 || !actions.rows.some((row) => notToday(row.when))) && (
            <Lines items={rest} empty={EMPTY.rest} />
          )}
        </Block>
        <ForecastSection data={data} />
        <InvestingSection data={data} />
        <MoneyWizSection data={data} />
        <BudgetsSection data={data} />
        <CardsSection data={data} />
        <div className="wt-pair">
          <Block id="changed" title="What changed since last week">
            <ShortList items={notes.changed} empty={EMPTY.changed} />
          </Block>
          <Block id="improvements" title="Improvements made this week">
            <ShortList items={notes.improvements} empty={EMPTY.improvements} />
          </Block>
        </div>
        <CheckedSection data={data} />
      </>
    </KeptAt.Provider>
  );
}
