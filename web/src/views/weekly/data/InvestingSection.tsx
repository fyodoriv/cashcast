import { useContext } from "react";
import { dateLabel, fiveDayOk, friendlyDates } from "../../../format";
import type { CalendarStep, FiveDayRow, Weekly, WeeklyText } from "../../../types";
import { Block, ReportButton, jumpToSection } from "../../reportParts";
import { Reasons } from "../top/ActionsList";
import { Answer, type Col, DataTable, DatedText, Fold, KeptAt, ageDays } from "./parts";

type Checks = Pick<Weekly, "today" | "holds" | "fiveDay">;
const limitOf = (r: FiveDayRow) => (r.status.startsWith("Monthly, from ") ? 35 : 5);

export function verified(r: FiveDayRow, today: string) {
  const old = [r.holdings, r.balance, r.orders].some(
    (value) => /^\d{4}-\d{2}-\d{2}$/.test(value) && ageDays(value, today) > limitOf(r),
  );
  return fiveDayOk(r.status) && !old;
}

function Accounts({ rows, today, passed }: { rows: FiveDayRow[]; today: string; passed: boolean }) {
  const keptAt = useContext(KeptAt);
  if (!rows.length) return null;
  // A pass of an earlier read never reads as a pass of now.
  const then = passed && keptAt ? " at that read" : "";
  const date = (key: "holdings" | "balance" | "orders", label: string): Col<FiveDayRow> => ({
    key,
    label,
    keep: true,
    text: (r) => friendlyDates(r[key]),
    cell: (r) => <DatedText text={r[key]} today={today} after={limitOf(r)} />,
  });
  const cols: Col<FiveDayRow>[] = [
    { key: "account", label: "Account", text: (r) => r.account, keep: true },
    date("holdings", "Holdings"),
    date("balance", "Balance"),
    date("orders", "Pending orders"),
    {
      key: "status",
      keep: true,
      label: "Status",
      text: (r) => r.status,
      cell: (r) => (
        <>
          <b>
            {fiveDayOk(r.status) && !passed ? "Outdated" : friendlyDates(r.status) || "Unknown"}
            {then}
          </b>
          {r.cause && <div>{friendlyDates(r.cause)}</div>}
        </>
      ),
    },
  ];
  return (
    <DataTable
      rows={rows}
      cols={cols}
      label={passed ? (then ? `Verified${then}` : "Verified accounts") : "Accounts to check"}
      rowKey={(r) => r.account}
      need={() => !passed}
      calm
      more={(n) => `Show dates for ${n} verified ${n === 1 ? "account" : "accounts"}${then}`}
    />
  );
}

/** Put all holds and failed checks before any proposed action. Early reads have no checks yet. */
export function InvestmentWarnings({ data }: { data: Checks | WeeklyText }) {
  const checks = "fiveDay" in data ? data.fiveDay : null;
  const failed = checks?.rows.filter((row) => !verified(row, data.today)) ?? [];
  return (
    <>
      {data.holds.length > 0 && (
        <ul className="wd-holds" aria-label="Investment holds">
          {data.holds.map((h) => (
            <li key={`${h.title}-${h.text}`} className="wd-hold">
              {h.title && <b>{friendlyDates(h.title)}. </b>}
              {friendlyDates(h.text)}
            </li>
          ))}
        </ul>
      )}
      {!checks ? (
        <p className="banner" role="note">
          Account checks are pending. Wait for the full report before acting.
        </p>
      ) : !checks.rows.length ? (
        <p className="banner" role="note">
          No account has dated checks yet, so no account counts as verified.
        </p>
      ) : (
        (failed.length > 0 || !checks.allVerified) && (
          <p className="banner" role="note">
            Check the investment accounts before acting. Verification is incomplete.
          </p>
        )
      )}
      <Accounts rows={failed} today={data.today} passed={false} />
    </>
  );
}

export function VerifiedAccounts({ data }: { data: Checks }) {
  return <Accounts rows={data.fiveDay.rows.filter((row) => verified(row, data.today))} today={data.today} passed />;
}

const byDate = (a: CalendarStep, b: CalendarStep) => (a.by || "9999").localeCompare(b.by || "9999");

function Steps({ steps, today }: { steps: CalendarStep[]; today: string }) {
  if (!steps.length) return null;
  return (
    <ol className="wd-steps">
      {steps.map((s) => {
        const overdue = !s.done && !!s.by && s.by < today;
        return (
          <li key={`${s.by}-${s.title}`} className={overdue ? "wd-need" : undefined}>
            <span className="wd-when">
              {s.by ? dateLabel(s.by) : "No date"}
              {overdue && <strong className="wd-old"> (overdue)</strong>}
              {s.done && <span className="muted"> (done)</span>}
            </span>{" "}
            <b>{friendlyDates(s.title)}</b>
            {s.action && s.action !== s.title && <div>{friendlyDates(s.action)}</div>}
            <Reasons why={s.why} planB={s.planB} />
          </li>
        );
      })}
    </ol>
  );
}

export function Calendar({ steps, today }: { steps: CalendarStep[]; today: string }) {
  if (!steps.length) return <p className="muted">No dated steps.</p>;
  const pending = steps.filter((s) => !s.done).sort(byDate);
  const done = steps.filter((s) => s.done).sort(byDate);
  const count = Math.max(3, pending.filter((s) => s.by && s.by <= today).length);
  const later = pending.slice(count);
  return (
    <>
      <Steps steps={pending.slice(0, count)} today={today} />
      {later.length > 0 && (
        <Fold summary={`Show ${later.length} later ${later.length === 1 ? "date" : "dates"}`}>
          <Steps steps={later} today={today} />
        </Fold>
      )}
      {done.length > 0 && (
        <Fold summary={`Show ${done.length} completed ${done.length === 1 ? "step" : "steps"}`}>
          <Steps steps={done} today={today} />
        </Fold>
      )}
    </>
  );
}

export function InvestingSection({ data }: { data: Weekly }) {
  const keptAt = useContext(KeptAt);
  const rows = data.fiveDay.rows;
  const passed = rows.filter((r) => verified(r, data.today)).length;
  const unverified = !rows.length || passed < rows.length || !data.fiveDay.allVerified;
  const warning = unverified || data.holds.length > 0;
  const overdue = data.calendar.some((s) => !s.done && s.by && s.by < data.today);
  return (
    <Block id="invest" title="Investments and RRSP">
      <Answer mark={warning || overdue || keptAt ? "look" : "fine"}>
        {rows.length
          ? `${passed} of ${rows.length} accounts verified${keptAt ? " at that read" : ""}.`
          : "No dated checks."}
        {data.holds.length > 0 && ` ${data.holds.length} ${data.holds.length === 1 ? "hold" : "holds"}.`}
      </Answer>
      {warning && <ReportButton onClick={() => jumpToSection("today")}>Review investment warnings</ReportButton>}
      <VerifiedAccounts data={data} />
      {!warning && (
        <>
          <h4>Dated steps</h4>
          <Calendar steps={data.calendar} today={data.today} />
        </>
      )}
      <a className="route-link" href="#/forecast?section=strategy">
        Open the strategy report
      </a>
    </Block>
  );
}
