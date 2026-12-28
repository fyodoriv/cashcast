import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { LoadLine, reading, useRead } from "../LoadStatus";
import { TableWrap } from "../TableWrap";
import { fetchWeekly, fetchWeeklyKept, fetchWeeklyStatus, fetchWeeklyText } from "../api";
import { dateLabel, dayLabel, friendlyDates } from "../format";
import type { SyncStatus, Weekly as WeeklyData, WeeklyKept, WeeklyText } from "../types";
import { Block, Lines, ReportButton, SectionNav, usePrintOpen } from "./reportParts";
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
import { InvestmentWarnings } from "./weekly/data/InvestingSection";
import { KeptAt } from "./weekly/data/parts";
import { ActionsList, ShortList, withoutActions } from "./weekly/top/ActionsList";
import { StatusTop } from "./weekly/top/StatusTop";

export interface WeeklyApi {
  load: (user: string, week?: string, refresh?: boolean, signal?: AbortSignal) => Promise<WeeklyData>;
  /** The live status table alone, to paint before the full report arrives. */
  status?: (user: string) => Promise<SyncStatus>;
  /** The last good report, shown at once while the fresh one is read (null: none kept). */
  kept?: (user: string, week?: string) => Promise<WeeklyKept | null>;
  /** The profile's text parts, which need no slow read. */
  text?: (user: string, week?: string) => Promise<WeeklyText>;
}

const realApi: WeeklyApi = {
  load: fetchWeekly,
  status: fetchWeeklyStatus,
  kept: fetchWeeklyKept,
  text: fetchWeeklyText,
};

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

/** Where the report on screen came from. It keeps its place on the page: only its words change. */
function ReadLine({ kept, readAt, busy }: { kept: WeeklyKept["kept"] | null; readAt: string | null; busy: boolean }) {
  let text = "";
  if (kept) {
    const when = clock(kept.readAt);
    const lead = kept.older ? `Older data, read at ${when}.` : `Read at ${when}.`;
    if (!busy) text = `${lead} The refresh did not finish: this is the last good report.`;
    else text = kept.older ? `${lead} Refreshing…` : `Read at ${when}, refreshing…`;
  } else if (readAt) {
    text = busy ? `Read at ${clock(readAt)}, refreshing…` : `Read at ${clock(readAt)}.`;
  }
  return (
    <p className={`muted read-line${kept?.older ? " read-older" : ""}`} aria-live="polite">
      {text}
    </p>
  );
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

/** The weekly report: what the Sunday page showed, rendered from the engine's data. */
export function Weekly({ user, api = realApi }: { user: string; api?: WeeklyApi }) {
  const [week, setWeek] = useWeek();
  const force = useRef(false);
  const key = `weekly|${user}|${week ?? ""}`;
  const read = useRead(
    key,
    (signal) => {
      const fresh = force.current;
      force.current = false;
      return api.load(user, week, fresh || undefined, signal);
    },
    { route: "/api/weekly" },
  );
  const [preview, setPreview] = useState<{
    key: string;
    saved?: WeeklyKept;
    early?: SyncStatus;
    text?: WeeklyText;
  }>({ key });
  const [history, setHistory] = useState<{ user: string; weeks: string[] }>();
  const { saved: cached, early, text } = preview.key === key && !read.data ? preview : {};
  // A saved report supplies measured numbers. The profile owns this week's holds, notes and actions.
  const saved = text?.live && cached?.report.week !== text.week ? undefined : cached;
  const data = read.data ?? (saved?.report.live && text?.live ? { ...saved.report, ...text } : saved?.report);
  const checkWarning = read.error
    ? "Account checks did not refresh. Wait for a successful read before acting."
    : saved?.kept.older
      ? "Account checks are outdated. Wait for the new report before acting."
      : reading(read)
        ? "Account checks are pending. Wait for a successful read before acting."
        : undefined;
  const availableWeeks = data?.weeks ?? text?.weeks;
  const weeks = availableWeeks ?? (history?.user === user ? history.weeks : []);
  const busy = reading(read);
  const readAt = read.readAt ? read.readAt.toISOString() : null;
  usePrintOpen();

  // Keep this person's options before the first selection clears the preview.
  // Otherwise the focused picker unmounts while the next week loads.
  useLayoutEffect(() => {
    if (availableWeeks) setHistory({ user, weeks: availableWeeks });
  }, [user, availableWeeks]);

  // The best-effort early parts (kept report, text, status). The slow read is `read` above.
  useEffect(() => {
    let live = true;
    setPreview({ key });
    // The last good report and the profile's text need no slow read: show them
    // at once, labelled, and let the fresh read replace them in place.
    // A kept copy describes the week when it was live. A dated link may now be an archive.
    if (!week && api.kept) {
      api
        .kept(user, week)
        .then((k) => {
          if (live && k) setPreview((p) => ({ ...p, saved: k }));
        })
        .catch(() => {});
    }
    if (api.text) {
      api
        .text(user, week)
        .then((t) => live && setPreview((p) => ({ ...p, text: t })))
        .catch(() => {});
    }
    // The status table alone is ready sooner: show it while the report loads.
    if (!week && api.status) {
      api
        .status(user)
        .then((st) => live && setPreview((p) => ({ ...p, early: st })))
        .catch(() => {});
    }
    return () => {
      live = false;
    };
  }, [user, week, api, key]);

  return (
    <section className="report">
      <div className="page-head">
        <h2>Weekly report</h2>
        <p className="lead">
          {data && !data.live
            ? `Saved week of ${dateLabel(data.week)}. Live numbers are not kept for past weeks. These notes reflect the plan at the time.`
            : week && !data
              ? `Selected week of ${dateLabel(week)}.`
              : "Review bills, transfers and the checks that need you."}
        </p>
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
          <ReportButton
            onClick={() => {
              force.current = true;
              read.reload();
            }}
            busy={busy}
          >
            {busy ? "Refreshing…" : "Refresh"}
          </ReportButton>
          <ReportButton onClick={() => window.print()}>Print or save as PDF</ReportButton>
        </div>
      </div>
      {(!data || read.error || read.phase >= 2) && (
        <LoadLine
          read={read}
          what={week ? "Reading the selected report" : "Reading this week's report"}
          failed={week ? "Could not read the selected report." : "Could not read this week's report."}
          minHeight={data || early || text ? "0" : "12rem"}
        />
      )}
      {(data || readAt) && <ReadLine kept={saved?.kept ?? null} readAt={readAt} busy={busy} />}
      {data && !data.live ? (
        <PastBody data={data} />
      ) : (
        <Body data={data} text={text} early={early} keptAt={saved?.kept.readAt} checkWarning={checkWarning} />
      )}
    </section>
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

function localDay() {
  const now = new Date();
  return [now.getFullYear(), String(now.getMonth() + 1).padStart(2, "0"), String(now.getDate()).padStart(2, "0")].join(
    "-",
  );
}

function PaymentDecisions({
  report,
  pending,
  cardsVerified,
}: { report: WeeklyText; pending: boolean; cardsVerified: boolean }) {
  const rows = report.actions.payments ?? [];
  const actionable = (r: (typeof rows)[number]) => r.status === "Pay" || r.status === "Transfer";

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
  const expired = today !== report.today;
  const allowed = (r: (typeof rows)[number]) =>
    !pending && !expired && r.asOf === report.today && (r.status !== "Pay" || cardsVerified);
  const ready = rows.filter((r) => actionable(r) && allowed(r));
  return (
    <Block id="payments" title="Pay or transfer now">
      <div className="money-now">
        <p className="muted">{dateLabel(report.today)} · Only you can send money.</p>
        <p aria-live="polite">
          <strong>
            {pending
              ? "Payment checks are incomplete."
              : expired
                ? "Refresh this dated review before acting."
                : ready.length
                  ? `${ready.length} manual ${ready.length === 1 ? "step" : "steps"} for you today`
                  : "No manual payment or transfer is confirmed."}
          </strong>
          {!ready.length &&
            " Check remaining statement balances, due dates and scheduled payments before sending money."}
        </p>
        {rows.length > 0 && (
          <ul>
            {rows.map((r) => {
              const blocked = expired || (!allowed(r) && r.status !== "Check" && r.status !== "Hold");
              return (
                <li key={r.subject}>
                  <strong>
                    {blocked ? "Check" : r.status} · {r.subject}
                  </strong>
                  <span>{blocked ? "Verify the latest balance, scheduled payments and funding first." : r.next}</span>
                  <small className="muted">
                    {r.asOf ? dayLabel(r.asOf) : "Date unknown"} · {r.evidence}
                  </small>
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </Block>
  );
}

const isToday = (when: string) => /today/i.test(when);
const notToday = (when: string) => !isToday(when);

/** The same Today section stays mounted as the full report replaces the early notes. */
function Body({
  data,
  text,
  early,
  keptAt,
  checkWarning,
}: {
  data?: WeeklyData;
  text?: WeeklyText;
  early?: SyncStatus;
  keptAt?: string;
  checkWarning?: string;
}) {
  const report = data ?? (text?.live ? text : null);
  if (!report) return early ? <StatusBlock status={early} /> : null;
  const { notes, actions } = report;
  const today = withoutActions(notes.today, actions, isToday);
  const rest = withoutActions(notes.restOfWeek, actions, notToday);
  return (
    <KeptAt.Provider value={keptAt ? clock(keptAt) : null}>
      {data && <SectionNav items={SECTIONS} />}
      <PaymentDecisions
        report={report}
        cardsVerified={
          !!data?.status?.checks.some(
            (c) => c.id === "card-sign" && c.state === "pass" && c.measuredOn === report.today,
          )
        }
        pending={
          !data ||
          !!checkWarning ||
          !!keptAt ||
          !data.status ||
          !!data.transfers?.error ||
          !!data.transfers?.notRead ||
          !!data.transfers?.holds?.length ||
          !!data.transfers?.caveat
        }
      />
      {data &&
        (data.status ? (
          <StatusBlock status={data.status} readOn={data.numbersAsOf} today={data.today} keptAt={keptAt} />
        ) : (
          <Block id="status" title="Weekly sync status">
            <p className="banner" role="note">
              Sync status is unknown.
            </p>
          </Block>
        ))}
      <Block id="today" title="Today">
        {data && checkWarning && (
          <p className="banner" role="note">
            {checkWarning}
          </p>
        )}
        <InvestmentWarnings data={report} />
        <ActionsList block={actions} only={isToday} />
        {(today.length > 0 || !actions.rows.some((row) => isToday(row.when))) && (
          <Lines items={today} empty={EMPTY.today} />
        )}
      </Block>
      {data && <OpenItemsSection data={data} />}
      {data && <TransfersSection data={data} />}
      <Block id="rest" title="Rest of this week">
        {data && checkWarning && (
          <p className="banner" role="note">
            {checkWarning}
          </p>
        )}
        {actions.rows.some((row) => notToday(row.when)) && <ActionsList block={actions} only={notToday} />}
        {(rest.length > 0 || !actions.rows.some((row) => notToday(row.when))) && (
          <Lines items={rest} empty={EMPTY.rest} />
        )}
      </Block>
      {data && (
        <>
          <ForecastSection data={data} checkWarning={checkWarning} />
          <InvestingSection data={data} />
          <MoneyWizSection data={data} />
          <BudgetsSection data={data} />
          <CardsSection data={data} />
        </>
      )}
      <div className="wt-pair">
        <Block id="changed" title="What changed since last week">
          <ShortList items={notes.changed} empty={EMPTY.changed} />
        </Block>
        <Block id="improvements" title="Improvements made this week">
          <ShortList items={notes.improvements} empty={EMPTY.improvements} />
        </Block>
      </div>
      {data && <CheckedSection data={data} />}
      {/* Keep late status below the early text so it does not move the notes. */}
      {!data && early && <StatusBlock status={early} />}
    </KeptAt.Provider>
  );
}
