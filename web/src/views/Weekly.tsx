import { useEffect, useRef, useState } from "react";
import { LoadLine, reading, useRead } from "../LoadStatus";
import { TableWrap } from "../TableWrap";
import { fetchWeekly, fetchWeeklyKept, fetchWeeklyStatus, fetchWeeklyText } from "../api";
import { dayLabel, friendlyDates } from "../format";
import type { SyncStatus, Weekly as WeeklyData, WeeklyKept, WeeklyText } from "../types";
import { Block, Lines, ReportButton, SectionNav } from "./reportParts";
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
import { KeptAt } from "./weekly/data/parts";
import { ActionsList, ShortList, withoutActions } from "./weekly/top/ActionsList";
import { StatusTop, usePrintOpen } from "./weekly/top/StatusTop";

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
  { id: "status", label: "Sync status" },
  { id: "today", label: "Today" },
  { id: "transfers", label: "Transfers" },
  { id: "rest", label: "This week" },
  { id: "changed", label: "Changes" },
  { id: "improvements", label: "Improvements" },
  { id: "moneywiz", label: "MoneyWiz" },
  { id: "budgets", label: "Budgets" },
  { id: "cards", label: "Cards" },
  { id: "forecast", label: "Forecast" },
  { id: "invest", label: "Investing" },
  { id: "open", label: "Open items" },
  { id: "checked", label: "Checked" },
];

/** One line per empty note section: which section, and what fills it. */
const EMPTY = {
  today: "Today has no note yet. The weekly run writes it into the profile's weekly notes (key today).",
  rest: "Rest of this week has no note yet. The weekly run fills it (key rest_of_week).",
  changed: "What changed has no note yet. The weekly run compares this week with the last (key changed).",
  improvements: "Improvements has no note yet. The weekly run lists the fixes it made (key improvements).",
  checked: "How it was checked has no note yet. The weekly run lists the checks it ran (key checked).",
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
  const [week, setWeek] = useState<string | undefined>(undefined);
  const force = useRef(false);
  const read = useRead(
    `weekly|${user}|${week ?? ""}`,
    (signal) => {
      const fresh = force.current;
      force.current = false;
      return api.load(user, week, fresh || undefined, signal);
    },
    { route: "/api/weekly" },
  );
  const [keptData, setKeptData] = useState<WeeklyData | null>(null);
  const [weeks, setWeeks] = useState<string[]>([]);
  const data = read.data ?? keptData;
  const busy = reading(read);
  const readAt = read.readAt ? read.readAt.toISOString() : null;
  const [early, setEarly] = useState<SyncStatus | null>(null);
  const [kept, setKept] = useState<WeeklyKept["kept"] | null>(null);
  const [text, setText] = useState<WeeklyText | null>(null);
  usePrintOpen();

  useEffect(() => {
    if (read.data) setWeeks(read.data.weeks);
  }, [read.data]);

  // The best-effort early parts (kept report, text, status). The slow read is `read` above.
  useEffect(() => {
    let live = true;
    setKeptData(null);
    setKept(null);
    setText(null);
    setEarly(null);
    let arrived = false;
    // The last good report and the profile's text need no slow read: show them
    // at once, labelled, and let the fresh read replace them in place.
    if (api.kept) {
      api
        .kept(user, week)
        .then((k) => {
          if (!live || arrived || !k) return;
          setKeptData(k.report);
          setKept(k.kept);
        })
        .catch(() => {});
    }
    if (api.text) {
      api
        .text(user, week)
        .then((t) => live && !arrived && setText(t))
        .catch(() => {});
    }
    // The status table alone is ready sooner: show it while the report loads.
    if (!week && api.status) {
      api
        .status(user)
        .then((st) => live && setEarly(st))
        .catch(() => {});
    }
    return () => {
      live = false;
      arrived = true;
    };
  }, [user, week, api]);

  // The slow read arrived: the kept report is replaced in place.
  useEffect(() => {
    if (read.data) {
      setKeptData(null);
      setKept(null);
    }
  }, [read.data]);

  return (
    <section className="report">
      <div className="page-head">
        <h2>Weekly report</h2>
        <p className="lead">Read from your data when you open it. Nothing leaves this computer.</p>
        <div className="report-tools">
          {weeks.length > 1 && (
            <label className="report-week">
              <span>Week</span>
              <select
                value={week ?? data?.week ?? weeks[0]}
                onChange={(e) => setWeek(e.target.value)}
                aria-label="week"
              >
                {weeks.map((w) => (
                  <option key={w} value={w}>
                    {dayLabel(w)}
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
          what="Reading this week's report"
          failed="Could not read this week's report."
          minHeight={data ? "0" : "12rem"}
        />
      )}
      {(data || readAt) && <ReadLine kept={kept} readAt={readAt} busy={busy} />}
      {!data && text && <TextParts text={text} />}
      {/* Below the text, so its late arrival pushes nothing down. */}
      {!data && early && <StatusBlock status={early} />}
      {data && <Body data={data} keptAt={kept?.readAt} />}
    </section>
  );
}

/** A past week: its notes and the numbers stored when its run started. No live numbers. */
function PastBody({ data }: { data: WeeklyData }) {
  const n = data.notes;
  const base = data.pastBaseline;
  return (
    <>
      <p className="banner" role="note">
        This is the week of {dayLabel(data.week)}. Live numbers are not kept for past weeks. Its notes are as they were
        written.
      </p>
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
      <Block id="today" title="Today">
        <Lines items={n.today} empty={EMPTY.today} />
      </Block>
      <Block id="rest" title="Rest of this week">
        <Lines items={n.restOfWeek} empty={EMPTY.rest} />
      </Block>
      <Block id="changed" title="What changed since last week">
        <Lines items={n.changed} empty={EMPTY.changed} />
      </Block>
      <Block id="improvements" title="Improvements made this week">
        <Lines items={n.improvements} empty={EMPTY.improvements} />
      </Block>
      <Block id="checked" title="How the review was checked">
        <Lines items={n.checked} empty={EMPTY.checked} />
      </Block>
    </>
  );
}

const isToday = (when: string) => /today/i.test(when);
const notToday = (when: string) => !isToday(when);

/** The profile's text parts alone, before any slow read: what the page can say at once. */
function TextParts({ text }: { text: WeeklyText }) {
  const n = text.notes;
  return (
    <>
      <Block id="today" title="Today">
        <Lines items={withoutActions(n.today, text.actions, isToday)} empty={EMPTY.today} />
        <ActionsList block={text.actions} only={isToday} />
      </Block>
      <Block id="rest" title="Rest of this week">
        <Lines items={withoutActions(n.restOfWeek, text.actions, notToday)} empty={EMPTY.rest} />
        <ActionsList block={{ ...text.actions, stale: false }} only={notToday} />
      </Block>
      <div className="wt-pair">
        <Block id="changed" title="What changed since last week">
          <ShortList items={n.changed} empty={EMPTY.changed} />
        </Block>
        <Block id="improvements" title="Improvements made this week">
          <ShortList items={n.improvements} empty={EMPTY.improvements} />
        </Block>
      </div>
    </>
  );
}

function Body({ data, keptAt }: { data: WeeklyData; keptAt?: string }) {
  if (!data.live || !data.status) return <PastBody data={data} />;
  const n = data.notes;
  return (
    <KeptAt.Provider value={keptAt ? clock(keptAt) : null}>
      <SectionNav items={SECTIONS} />
      <StatusBlock status={data.status} readOn={data.numbersAsOf} today={data.today} keptAt={keptAt} />
      <Block id="today" title="Today">
        <Lines items={withoutActions(n.today, data.actions, isToday)} empty={EMPTY.today} />
        <ActionsList block={data.actions} only={isToday} />
      </Block>
      <TransfersSection data={data} />
      <Block id="rest" title="Rest of this week">
        <Lines items={withoutActions(n.restOfWeek, data.actions, notToday)} empty={EMPTY.rest} />
        <ActionsList block={{ ...data.actions, stale: false }} only={notToday} />
      </Block>
      <div className="wt-pair">
        <Block id="changed" title="What changed since last week">
          <ShortList items={n.changed} empty={EMPTY.changed} />
        </Block>
        <Block id="improvements" title="Improvements made this week">
          <ShortList items={n.improvements} empty={EMPTY.improvements} />
        </Block>
      </div>
      <MoneyWizSection data={data} />
      <BudgetsSection data={data} />
      <CardsSection data={data} />
      <ForecastSection data={data} />
      <InvestingSection data={data} />
      <OpenItemsSection data={data} />
      <CheckedSection data={data} />
    </KeptAt.Provider>
  );
}
