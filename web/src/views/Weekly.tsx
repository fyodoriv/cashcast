import { useEffect, useRef, useState } from "react";
import { TableWrap } from "../TableWrap";
import { fetchWeekly, fetchWeeklyStatus } from "../api";
import { dayLabel, friendlyDates, money, monthLabel, pct } from "../format";
import type {
  AccountRow,
  BudgetsBlock,
  CheckState,
  SyncCheck,
  SyncStatus,
  TransferRow,
  Weekly as WeeklyData,
} from "../types";
import { ActionsTable, Block, Calendar, FiveDayTable, Lines, ReportButton, SectionNav } from "./reportParts";

export interface WeeklyApi {
  load: (user: string, week?: string, refresh?: boolean) => Promise<WeeklyData>;
  /** The live status table alone, to paint before the full report arrives. */
  status?: (user: string) => Promise<SyncStatus>;
}

const realApi: WeeklyApi = { load: fetchWeekly, status: fetchWeeklyStatus };

const WORD: Record<CheckState, string> = {
  pass: "Pass",
  open: "Open",
  blocked: "Blocked on you",
  unknown: "Unknown",
};

const SECTIONS = [
  { id: "status", label: "Sync status" },
  { id: "today", label: "Today" },
  { id: "rest", label: "This week" },
  { id: "changed", label: "Changes" },
  { id: "improvements", label: "Improvements" },
  { id: "moneywiz", label: "MoneyWiz" },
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

function StateMark({ state }: { state: CheckState }) {
  // A word and a shape, never colour alone.
  const shape = state === "pass" ? "✓" : state === "unknown" ? "?" : state === "blocked" ? "■" : "▲";
  return (
    <span className={`state state-${state}`}>
      <span aria-hidden="true">{shape}</span> {WORD[state]}
    </span>
  );
}

function ChecksTable({ checks, hasBase, label }: { checks: SyncCheck[]; hasBase: boolean; label: string }) {
  return (
    <TableWrap>
      <table className="status-table" aria-label={label}>
        <thead>
          <tr>
            <th scope="col">State</th>
            <th scope="col">Check</th>
            <th scope="col">Now</th>
            <th scope="col">Target</th>
            {hasBase && <th scope="col">At week start</th>}
            <th scope="col">Measured</th>
            <th scope="col">Next step</th>
          </tr>
        </thead>
        <tbody>
          {checks.map((c: SyncCheck) => (
            <tr key={c.id} className={`row-${c.state}`}>
              <td>
                <StateMark state={c.state} />
              </td>
              <td>
                <b>{c.label}</b>
                {c.why && <span className="muted block"> {friendlyDates(c.why)}</span>}
                {c.items && c.items.length > 0 && (
                  <ul className="muted">
                    {c.items.map((i) => (
                      <li key={i.name}>
                        {i.name}: {i.count}. {i.next.text} ({i.next.who === "you" ? "you" : "agent"})
                      </li>
                    ))}
                  </ul>
                )}
              </td>
              <td>{friendlyDates(c.value)}</td>
              <td>{c.target}</td>
              {hasBase && <td>{c.baseline ? friendlyDates(c.baseline) : "—"}</td>}
              <td>{c.measuredOn ? dayLabel(c.measuredOn) : "—"}</td>
              <td>
                {c.state === "pass" ? (
                  "—"
                ) : (
                  <>
                    {c.next.text} <span className="muted">({c.next.who === "you" ? "you" : "agent"})</span>
                    {c.link && (
                      <>
                        {" "}
                        <a href={c.link}>Open</a>
                      </>
                    )}
                  </>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </TableWrap>
  );
}

/** The first block: one computed line, what is not finished, then the passed checks folded away. */
export function StatusBlock({ status }: { status: SyncStatus }) {
  const { overall } = status;
  const hasBase = status.checks.some((c) => c.baseline);
  const left = status.checks.filter((c) => c.state !== "pass");
  const passed = status.checks.filter((c) => c.state === "pass");
  return (
    <Block id="status" title="Weekly sync status">
      <output className={`sync-line sync-${overall.style}`}>{overall.line}</output>
      {status.baselineOn && <p className="muted">Start of week values were read on {dayLabel(status.baselineOn)}.</p>}
      {left.length > 0 && <ChecksTable checks={left} hasBase={hasBase} label="Checks not finished" />}
      {passed.length > 0 && (
        <details className="passed-checks">
          <summary>
            {passed.length} {passed.length === 1 ? "check passes" : "checks pass"}: show them
          </summary>
          <ChecksTable checks={passed} hasBase={hasBase} label="Checks that pass" />
        </details>
      )}
    </Block>
  );
}

/** The budgets check as a table, its count line and the fixes it names. */
function BudgetsTable({ block }: { block: BudgetsBlock }) {
  if (block.error) return <p className="banner">Budgets not read: {friendlyDates(block.error)}</p>;
  const rows = block.rows ?? [];
  if (rows.length === 0) return <p className="muted">{block.empty ?? "MoneyWiz holds no budget."}</p>;
  return (
    <>
      {block.summary && <p>{block.summary}</p>}
      <TableWrap>
        <table aria-label="Budgets check">
          <thead>
            <tr>
              {(block.headers ?? []).map((h) => (
                <th key={h} scope="col">
                  {h}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r[0]}>
                {r.map((c, i) => (
                  // biome-ignore lint/suspicious/noArrayIndexKey: the columns have a fixed order
                  <td key={i}>{friendlyDates(c)}</td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </TableWrap>
      {(block.notes ?? []).length > 0 && (
        <ul className="report-list">
          {(block.notes ?? []).map((n) => (
            <li key={n}>{n}</li>
          ))}
        </ul>
      )}
    </>
  );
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

/** The count of rows that need a category decision, the same number as the status check. */
function CategoryLine({ status }: { status: SyncStatus }) {
  const c = status.checks.find((x) => x.id === "category-decisions");
  if (!c) return null;
  const n = Number.parseInt(c.value, 10);
  if (c.state === "unknown" || Number.isNaN(n))
    return <p className="muted">The category count was not read. {c.why && friendlyDates(c.why)}</p>;
  if (n === 0) return <p>No item needs a category decision.</p>;
  return (
    <p>
      <a href={c.link ?? "/#/fixcategories"}>
        {n} {n === 1 ? "item needs" : "items need"} a decision
      </a>{" "}
      in Fix categories.
    </p>
  );
}

function AccountsTable({ rows }: { rows: AccountRow[] }) {
  if (rows.length === 0) return <p className="muted">No MoneyWiz account was read.</p>;
  return (
    <TableWrap>
      <table aria-label="MoneyWiz accounts against the bank">
        <thead>
          <tr>
            <th scope="col">Account</th>
            <th scope="col" className="num">
              MoneyWiz
            </th>
            <th scope="col" className="num">
              Bank
            </th>
            <th scope="col" className="num">
              Difference
            </th>
            <th scope="col">Last export day</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.account} className={r.off ? "row-open" : undefined}>
              <td>{r.account}</td>
              <td className="num">{r.moneywiz ?? "—"}</td>
              <td className="num">{r.bank ?? "—"}</td>
              <td className="num">{r.difference == null ? "—" : r.off ? <b>{r.difference}</b> : r.difference}</td>
              <td>{r.lastDay ? dayLabel(r.lastDay) : "—"}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </TableWrap>
  );
}

function TransfersTable({ block }: { block: WeeklyData["transfers"] }) {
  if (block.notRead) return <p className="muted">{block.notRead}</p>;
  if (block.error) return <p className="banner">Transfer plan not read: {friendlyDates(block.error)}</p>;
  if (block.rows.length === 0) return <p className="muted">No transfer is needed today.</p>;
  return (
    <TableWrap>
      <table aria-label="Transfer plan">
        <thead>
          <tr>
            <th scope="col">From</th>
            <th scope="col">To</th>
            <th scope="col" className="num">
              Amount
            </th>
            <th scope="col">By</th>
            <th scope="col">Why</th>
          </tr>
        </thead>
        <tbody>
          {block.rows.map((r: TransferRow) => (
            <tr key={`${r.kind}-${r.from}-${r.to}-${r.by}`}>
              <td>{r.from}</td>
              <td>{r.to}</td>
              <td className="num">
                <b>{r.amount}</b>
              </td>
              <td>{dayLabel(r.by)}</td>
              <td>{r.why}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </TableWrap>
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

function Body({ data }: { data: WeeklyData }) {
  if (!data.live || !data.status) return <PastBody data={data} />;
  const n = data.notes;
  const f = data.forecast;
  return (
    <>
      <SectionNav items={SECTIONS} />
      <StatusBlock status={data.status} />
      <Block id="today" title="Today">
        <Lines items={n.today} empty={EMPTY.today} />
        <ActionsTable block={data.actions} only={(w) => /today/i.test(w)} />
        <h4>Transfer plan</h4>
        <TransfersTable block={data.transfers} />
      </Block>
      <Block id="rest" title="Rest of this week">
        <Lines items={n.restOfWeek} empty={EMPTY.rest} />
        <ActionsTable block={{ ...data.actions, stale: false }} only={(w) => !/today/i.test(w)} />
      </Block>
      <Block id="changed" title="What changed since last week">
        <Lines items={n.changed} empty={EMPTY.changed} />
      </Block>
      <Block id="improvements" title="Improvements made this week">
        <Lines items={n.improvements} empty={EMPTY.improvements} />
      </Block>
      <Block id="moneywiz" title="MoneyWiz">
        {data.moneywiz.error ? (
          <p className="banner">Bank sync not read: {friendlyDates(data.moneywiz.error)}</p>
        ) : (
          <p>
            {data.moneywiz.toAdd} rows to add across {data.moneywiz.accounts} accounts
            {data.moneywiz.coverage
              ? `; ${data.moneywiz.coverage.percent} % of MoneyWiz rows since ${dayLabel(data.moneywiz.coverage.since)} have a bank row`
              : ""}
            .
          </p>
        )}
        <h4>Accounts against the bank</h4>
        <AccountsTable rows={data.moneywiz.rows ?? []} />
        <h4>Category review</h4>
        <CategoryLine status={data.status} />
        <h4>Budgets</h4>
        <BudgetsTable block={data.budgets} />
      </Block>
      <Block id="cards" title="Cards">
        {data.cards ? (
          <TableWrap>
            <table>
              <thead>
                <tr>
                  <th scope="col">Category</th>
                  <th scope="col">Card</th>
                  <th scope="col" className="num">
                    A year
                  </th>
                  <th scope="col" className="num">
                    Rate
                  </th>
                </tr>
              </thead>
              <tbody>
                {data.cards.routes.map((r) => (
                  <tr key={`${r.category}-${r.card}`}>
                    <td>{r.category}</td>
                    <td>{r.card}</td>
                    <td className="num">{money(r.amount)}</td>
                    <td className="num">{pct(r.rate, 1)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </TableWrap>
        ) : (
          <p className="muted">No card plan yet.</p>
        )}
      </Block>
      <Block id="forecast" title="Forecast">
        {f.low ? (
          <p>
            Lowest month end: <b>{money(f.low.end)}</b> in {monthLabel(f.low.month)}
            {f.floor != null && f.low.end < f.floor ? " (under your floor plus margin)" : ""}.
          </p>
        ) : (
          <p className="muted">No forecast yet.</p>
        )}
        {f.by && (
          <p>
            Can invest today: <b>{f.investToday == null ? "unknown" : money(f.investToday)}</b>. Forecast to invest by{" "}
            {monthLabel(f.by)}: <b>{f.total == null ? "unknown" : money(f.total)}</b>, if the income arrives.
          </p>
        )}
        {f.rows.length > 0 && (
          <TableWrap>
            <table>
              <thead>
                <tr>
                  <th scope="col">Month</th>
                  <th scope="col" className="num">
                    Net
                  </th>
                  <th scope="col" className="num">
                    Forecast to invest
                  </th>
                  <th scope="col" className="num">
                    Month end
                  </th>
                </tr>
              </thead>
              <tbody>
                {f.rows.map((r) => (
                  <tr key={r.month}>
                    <td>{monthLabel(r.month)}</td>
                    <td className="num">{money(r.net)}</td>
                    <td className="num">{money(r.toInvest)}</td>
                    <td className="num">
                      <b>{money(r.end)}</b>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </TableWrap>
        )}
        <p>
          <a href="#/forecast">Open the full forecast</a>
        </p>
      </Block>
      <Block id="invest" title="Investments and RRSP">
        <h4>Five-day check</h4>
        <FiveDayTable rows={data.fiveDay.rows} />
        {data.holds.map((h) => (
          <p key={`${h.title}-${h.text}`} className="banner" role="note">
            {h.title && <b>{h.title}. </b>}
            {h.text}
          </p>
        ))}
        <h4>Dated steps</h4>
        <Calendar steps={data.calendar} />
        <p>
          <a href="#/strategy">Open the strategy report</a>
        </p>
      </Block>
      <Block id="open" title="Open items with steps">
        {n.asks.length === 0 && data.tasks.length === 0 && <p className="muted">No open item.</p>}
        {n.asks.map((a) => (
          <div key={a.title} className="ask">
            <h4>{a.title}</h4>
            <ol>
              {a.steps.map((s) => (
                <li key={s}>{s}</li>
              ))}
            </ol>
          </div>
        ))}
        {data.tasks.length > 0 && (
          <TableWrap>
            <table>
              <thead>
                <tr>
                  <th scope="col">Due</th>
                  <th scope="col">Task</th>
                  <th scope="col">Kind</th>
                </tr>
              </thead>
              <tbody>
                {data.tasks.slice(0, 12).map((t) => (
                  <tr key={t.id}>
                    <td>{t.due ? dayLabel(t.due) : "—"}</td>
                    <td>{t.title}</td>
                    <td>{t.risk}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </TableWrap>
        )}
      </Block>
      <Block id="checked" title="How the review was checked">
        <Lines items={n.checked} empty={EMPTY.checked} />
      </Block>
    </>
  );
}
