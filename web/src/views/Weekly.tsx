import { useEffect, useRef, useState } from "react";
import { TableWrap } from "../TableWrap";
import { fetchWeekly, fetchWeeklyStatus } from "../api";
import { dayLabel, friendlyDates } from "../format";
import type { SyncStatus, Weekly as WeeklyData } from "../types";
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
import { ActionsList, ShortList, withoutActions } from "./weekly/top/ActionsList";
import { StatusTop, usePrintOpen } from "./weekly/top/StatusTop";

export interface WeeklyApi {
  load: (user: string, week?: string, refresh?: boolean) => Promise<WeeklyData>;
  /** The live status table alone, to paint before the full report arrives. */
  status?: (user: string) => Promise<SyncStatus>;
}

const realApi: WeeklyApi = { load: fetchWeekly, status: fetchWeeklyStatus };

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
export function StatusBlock({ status, readOn, today }: { status: SyncStatus; readOn?: string; today?: string }) {
  return <StatusTop status={status} readOn={readOn} today={today} />;
}

/** The weekly report: what the Sunday page showed, rendered from the engine's data. */
export function Weekly({ user, api = realApi }: { user: string; api?: WeeklyApi }) {
  const [data, setData] = useState<WeeklyData | null>(null);
  const [early, setEarly] = useState<SyncStatus | null>(null);
  const [week, setWeek] = useState<string | undefined>(undefined);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [tick, setTick] = useState(0);
  const force = useRef(false);
  usePrintOpen();

  // biome-ignore lint/correctness/useExhaustiveDependencies: tick re-runs the read on "Refresh"
  useEffect(() => {
    let live = true;
    setBusy(true);
    const fresh = force.current;
    force.current = false;
    // The status table alone is ready sooner: show it while the report loads.
    if (!week && api.status) {
      api
        .status(user)
        .then((st) => live && setEarly(st))
        .catch(() => {});
    }
    api
      .load(user, week, fresh || undefined)
      .then((d) => {
        if (!live) return;
        setData(d);
        setError("");
      })
      .catch((e: Error) => live && setError(e.message))
      .finally(() => live && setBusy(false));
    return () => {
      live = false;
    };
  }, [user, week, api, tick]);

  return (
    <section className="report">
      <div className="page-head">
        <h2>Weekly report</h2>
        <p className="lead">Read from your data when you open it. Nothing leaves this computer.</p>
        <div className="report-tools">
          {data && data.weeks.length > 1 && (
            <label className="report-week">
              <span>Week</span>
              <select value={data.week} onChange={(e) => setWeek(e.target.value)} aria-label="week">
                {data.weeks.map((w) => (
                  <option key={w} value={w}>
                    {dayLabel(w)}
                    {w === data.weeks[0] ? " (latest)" : ""}
                  </option>
                ))}
              </select>
            </label>
          )}
          <ReportButton
            onClick={() => {
              force.current = true;
              setTick(tick + 1);
            }}
            busy={busy}
          >
            {busy ? "Refreshing…" : "Refresh"}
          </ReportButton>
          <ReportButton onClick={() => window.print()}>Print or save as PDF</ReportButton>
        </div>
      </div>
      {error && (
        <p className="banner" role="alert">
          {error}
        </p>
      )}
      {!data && !error && <p className="muted">Reading this week's report…</p>}
      {!data && early && <StatusBlock status={early} />}
      {data && <Body data={data} />}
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

function Body({ data }: { data: WeeklyData }) {
  if (!data.live || !data.status) return <PastBody data={data} />;
  const n = data.notes;
  return (
    <>
      <SectionNav items={SECTIONS} />
      <StatusBlock status={data.status} readOn={data.numbersAsOf} today={data.today} />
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
    </>
  );
}
