import { dayLabel, fiveDayOk } from "../../../format";
import type { CalendarStep, FiveDayRow, Weekly as WeeklyData } from "../../../types";
import { Block } from "../../reportParts";
import { Answer, type Col, DataTable, DatedText, Fold, firstSentence, shortDates } from "./parts";

/** The five calendar days rule: a date older than this is old. */
const FIVE = 5;

/** A monthly account's dates are old only after 35 days. */
const limitOf = (r: FiveDayRow) => (r.status.startsWith("Monthly, from ") ? 35 : FIVE);

const byDate = (a: CalendarStep, b: CalendarStep) => (a.by || "9999").localeCompare(b.by || "9999");

function Step({ s, today }: { s: CalendarStep; today: string }) {
  const overdue = !s.done && !!s.by && s.by < today;
  return (
    <li className={overdue ? "wd-need" : undefined}>
      <span className="wd-when">
        {overdue && (
          <span className="wd-flag">
            <span aria-hidden="true">▲</span>
          </span>
        )}
        {s.by ? dayLabel(s.by) : "No date"}
        {overdue && <b className="wd-old"> · overdue</b>}
        {s.done && <span className="muted"> · done</span>}
      </span>{" "}
      · <b>{s.title}</b> · {s.action}
      {(s.why || s.planB) && (
        <details className="wd-why">
          <summary>Why, and plan B</summary>
          {s.why && <p>{s.why}</p>}
          {s.planB && <p>Plan B: {s.planB}</p>}
        </details>
      )}
    </li>
  );
}

export function InvestingSection({ data }: { data: WeeklyData }) {
  const today = data.today;
  const rows = data.fiveDay.rows;
  const verified = rows.filter((r) => fiveDayOk(r.status)).length;
  const steps = [...data.calendar].sort(byDate);
  const overdue = steps.filter((s) => !s.done && s.by && s.by < today);
  const upcoming = steps.filter((s) => !s.done && !(s.by && s.by < today));
  const shownUp = upcoming.slice(0, Math.max(0, 3 - overdue.length));
  const later = [...upcoming.slice(shownUp.length), ...steps.filter((s) => s.done)];
  const nextDate = upcoming[0]?.by;
  const look = verified < rows.length || data.holds.length > 0 || overdue.length > 0 || rows.length === 0;
  const cols: Col<FiveDayRow>[] = [
    { key: "account", label: "Account", text: (r) => r.account, keep: true },
    {
      key: "holdings",
      label: "Holdings",
      text: (r) => shortDates(r.holdings),
      cell: (r) => <DatedText text={r.holdings} today={today} after={limitOf(r)} />,
    },
    {
      key: "balance",
      label: "Balance",
      text: (r) => shortDates(r.balance),
      cell: (r) => <DatedText text={r.balance} today={today} after={limitOf(r)} />,
    },
    {
      key: "orders",
      label: "Pending orders",
      text: (r) => shortDates(r.orders),
      cell: (r) => <DatedText text={r.orders} today={today} after={limitOf(r)} />,
    },
    {
      key: "status",
      quiet: true,
      label: "Status",
      text: (r) => `${r.status}${r.cause ? ` ${firstSentence(shortDates(r.cause))[0]}` : ""}`,
      cell: (r) => (
        <>
          <b>{r.status}</b>
          {r.cause && <span className="muted"> · {firstSentence(shortDates(r.cause))[0]}</span>}
        </>
      ),
    },
  ];
  return (
    <Block id="invest" title="Investments and RRSP">
      <Answer mark={look ? "look" : "fine"}>
        {rows.length === 0
          ? "No account has dated checks yet, so no account counts as verified."
          : `${verified} of ${rows.length} accounts verified`}
        {data.holds.length > 0 ? `; ${data.holds.length} ${data.holds.length === 1 ? "hold" : "holds"}` : ""}
        {nextDate ? `; next date ${dayLabel(nextDate)}` : ""}.
      </Answer>
      {data.holds.length > 0 && (
        <ul className="wd-holds">
          {data.holds.map((h) => {
            const [one, rest] = firstSentence(h.text);
            return (
              <li key={`${h.title}-${h.text}`} className="wd-hold">
                {h.title && <b>{h.title}. </b>}
                {one}
                {rest && (
                  <details className="wd-why">
                    <summary>Full text</summary>
                    <p>{rest}</p>
                  </details>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {rows.length > 0 && (
        <DataTable
          rows={rows}
          cols={cols}
          label="Five-day check"
          rowKey={(r) => r.account}
          need={(r) => !fiveDayOk(r.status)}
          calm
          more={(n, all) => (all ? `Show all ${n}, all verified` : `Show ${n} more, all verified`)}
        />
      )}
      <h4>Dated steps</h4>
      {steps.length === 0 ? (
        <p className="muted">No dated steps.</p>
      ) : (
        <>
          <ol className="wd-steps">
            {[...overdue, ...shownUp].map((s) => (
              <Step key={`${s.by}-${s.title}`} s={s} today={today} />
            ))}
          </ol>
          {later.length > 0 && (
            <Fold summary={`Show ${later.length} later ${later.length === 1 ? "date" : "dates"}`}>
              <ol className="wd-steps">
                {later.map((s) => (
                  <Step key={`${s.by}-${s.title}`} s={s} today={today} />
                ))}
              </ol>
            </Fold>
          )}
        </>
      )}
      <p>
        <a href="#/strategy">Open the strategy report</a>
      </p>
    </Block>
  );
}
