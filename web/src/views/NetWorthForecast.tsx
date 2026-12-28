import type { ReactNode } from "react";
import { NetWorthFan } from "../ForecastFan";
import { TableWrap } from "../TableWrap";
import { dateLabel, friendlyDates, methodLabel, money, monthLabel, pct, plainMethods, sign } from "../format";
import type { NetWorthAssumption, NetWorthForecast, NetWorthLearning, NetWorthMiss } from "../types";

// Net worth by month, the assumptions behind it, and how the forecast is learning.
// The engine sends one object (plan.netWorthForecast); this file only shows it.

const PART_NAMES = { cash: "cash", investments: "investments", crypto: "crypto", debts: "debts" } as const;

/** The part of a miss with the biggest error, so the page can say what was wrong. */
export function biggestPart(miss: NetWorthMiss): { part: keyof typeof PART_NAMES; amount: number } {
  let best: keyof typeof PART_NAMES = "cash";
  for (const part of Object.keys(PART_NAMES) as (keyof typeof PART_NAMES)[]) {
    if (Math.abs(miss.byPart[part]) > Math.abs(miss.byPart[best])) best = part;
  }
  return { part: best, amount: miss.byPart[best] };
}

/** `byPart` is forecast minus actual (same as `bin/cashcast backtest`). Say which way, in words. */
export function missWords(part: keyof typeof PART_NAMES, amount: number): string {
  const size = money(Math.abs(amount));
  if (Math.abs(amount) < 0.5) return `${PART_NAMES[part]}: forecast was right`;
  if (part === "debts") return `debts: forecast had ${size} too ${amount > 0 ? "much" : "little"} debt`;
  return `${PART_NAMES[part]}: forecast ${size} too ${amount > 0 ? "high" : "low"}`;
}

/** Small rates (a fund fee of 0.19 %) keep two digits; the rest one. */
const percent = (x: number) => {
  const digits = x !== 0 && Math.abs(x) < 0.01 ? 2 : 1;
  return `${(x * 100).toFixed(digits).replace(/\.0+$/, "")} %`;
};

/** One number in its unit: a rate a year, a share (ratio) in percent, or dollars a month. */
function inUnit(x: number, unit: string): string {
  if (unit === "per_year") return `${percent(x)} a year`;
  if (unit === "ratio") return percent(x);
  if (unit === "per_month") return money(x);
  return String(x);
}

export function assumptionValue(a: NetWorthAssumption): string {
  return inUnit(a.value, a.unit);
}

export function assumptionRange(a: NetWorthAssumption): string {
  if (a.low == null || a.high == null) return "—";
  if (a.low === a.high) return "One value";
  const short = (x: number) =>
    inUnit(x, a.unit)
      .replace(/ a (year|month)$/, "")
      .replace(/ %$/, "");
  const end = a.unit === "per_month" ? "" : a.unit === "ratio" ? " %" : " % a year";
  return `${short(a.low)} to ${short(a.high)}${end}`;
}

/** Where to change it, in plain words: no assumption ids and no bare config keys. */
export function plainWhere(where: string | null): string {
  if (!where || /not changeable/i.test(where)) return "Not changeable yet";
  return where
    .replace(/,?\s*\bid [\w-]+/g, "")
    .replace(/^[\w.]+ in your /, "Your ")
    .replace(/^knowledge\//, "Your knowledge/")
    .trim();
}

/** A card with a credit has a negative debt. Say who owes whom, never "$-785". */
export function debtText(x: number): string {
  return x < 0 ? `${money(-x)} owed to you` : money(x);
}

const SURE: Record<NetWorthAssumption["confidence"], string> = {
  verified: "verified",
  estimate: "estimate",
  heuristic: "rule of thumb",
};

const RANGE_NOTE = "The range comes from past forecast misses and market swings. It is not a guarantee.";
const DO_NOTHING_NOTE = "New money kept as cash.";

/** Debt as the engine words it (a credit is "$X owed to you"); the number only when there is no note. */
export function debtCell(note: string | null | undefined, debts: number): string {
  return note ?? debtText(debts);
}

export function NetWorthForecastView({ data }: { data: NetWorthForecast }) {
  const noRange = data.months.length > 0 && data.months.every((m) => m.low == null || m.high == null);
  const last = data.months[data.months.length - 1];
  const warnings = data.warnings.filter((w) => w.trim());
  return (
    <div className="networth">
      <div className="page-head">
        <h2 id="net-worth-forecast" tabIndex={-1}>
          Net worth by month
        </h2>
        <span className="muted">As of {dateLabel(data.asOf)}</span>
        {data.status === "no-net-total" && (
          <p className="lead">
            No net worth forecast yet because there is no net total to start from. Add your balances (run{" "}
            <code>bin/cashcast status</code> to see what is missing), then refresh.
          </p>
        )}
        {data.status === "no-forecast" && (
          <p className="lead">
            No net worth forecast yet because the cash forecast is blocked. Check the balance forecast above for missing
            inputs.
          </p>
        )}
        {data.status === "no-forecast" && data.start && <Start start={data.start} />}
        {data.status === "ok" && last && <Lead data={data} noRange={noRange} />}
        {warnings.length > 0 && (
          <div className="forecast-warnings">
            <h3>What affects this estimate</h3>
            <ul>
              {warnings.map((w) => (
                <li className="banner" key={w}>
                  {friendlyDates(w)}
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>
      {data.status === "ok" && data.months.length > 0 && (
        <>
          <div className="panel">
            <NetWorthFan months={data.months} />
            <p className="legend">
              <span>
                <span className="swatch end" />
                expected net worth (solid line)
              </span>
              {!noRange && (
                <span>
                  <span className="swatch range" />
                  range from past misses and market swings
                </span>
              )}
              <span>
                <span className="swatch base" />
                do nothing (dashed line): {data.doNothingNote ?? DO_NOTHING_NOTE}
              </span>
            </p>
          </div>
          <MonthTable data={data} noRange={noRange} />
        </>
      )}
      <Assumptions items={data.assumptions} />
      {data.learning && <Learning learning={data.learning} firstMonth={data.months[0]?.month ?? null} />}
    </div>
  );
}

function Start({ start }: { start: NonNullable<NetWorthForecast["start"]> }) {
  return (
    <p className="lead">
      Where you start today: net worth <b>{money(start.netWorth)}</b>. Cash <b>{money(start.cash)}</b>, investments{" "}
      <b>{money(start.investments)}</b>, crypto <b>{money(start.crypto)}</b>, debts{" "}
      <b>{debtCell(start.debtsNote, start.debts)}</b>.
    </p>
  );
}

function Lead({ data, noRange }: { data: NetWorthForecast; noRange: boolean }) {
  const last = data.months[data.months.length - 1];
  return (
    <p className="lead">
      By <b>{monthLabel(last.month)}</b> we expect your net worth to be about <b>{money(last.netWorth)}</b>
      {noRange || last.low == null || last.high == null ? (
        <>. {noRange ? "There is no range yet, so no band is shown." : "There is no range for this month."}</>
      ) : (
        <>
          , inside a range of <b>{money(last.low)}</b> to <b>{money(last.high)}</b>. {data.rangeNote ?? RANGE_NOTE}
        </>
      )}{" "}
      <span>
        Amounts are nominal and before tax. After inflation that is about <b>{money(last.realNetWorth)}</b> in today’s
        dollars. Doing nothing would give <b>{money(last.doNothing)}</b>. {data.doNothingNote ?? DO_NOTHING_NOTE}
      </span>
      <span>{investSentence(data)}</span>
    </p>
  );
}

function investSentence(data: NetWorthForecast): ReactNode {
  const total = data.months.reduce((a, m) => a + m.toInvest, 0);
  const payroll = data.months.reduce((a, m) => a + m.payroll, 0);
  const next = data.months.find((m) => m.toInvest > 0);
  if (!next) return "No investing from cash is forecast in these months.";
  return (
    <>
      Over these months you are expected to invest <b>{money(total)}</b> from cash
      {payroll !== 0 && (
        <>
          , and <b>{money(payroll)}</b> more through payroll
        </>
      )}
      . Next month to invest: <b>{monthLabel(next.month)}</b> ({money(next.toInvest)}).
    </>
  );
}

function Assumptions({ items }: { items: NetWorthAssumption[] }) {
  if (items.length === 0) return null;
  return (
    <details className="panel assumptions">
      <summary>
        <h3>Assumptions and sources ({items.length})</h3>
      </summary>
      <p className="lead">
        These are planning numbers, not predictions of the market. Each row says where to make a change.
      </p>
      <TableWrap>
        <table>
          <thead>
            <tr>
              <th>What we assume, and where to change it</th>
              <th className="num">Value</th>
              <th className="num">Range</th>
              <th>Source and date</th>
              <th>How sure</th>
            </tr>
          </thead>
          <tbody>
            {items.map((a) => (
              <tr key={a.id}>
                <td>
                  {a.label}
                  <small className="where">Change it: {plainWhere(a.changeWhere)}</small>
                </td>
                <td className="num">
                  <b>{assumptionValue(a)}</b>
                </td>
                <td className="num">{assumptionRange(a)}</td>
                <td>
                  {a.source ? (
                    <a className="route-link" href={a.source} target="_blank" rel="noreferrer noopener">
                      Source
                    </a>
                  ) : (
                    "No source"
                  )}
                  {a.asOf ? `, ${dateLabel(a.asOf)}` : ""}
                </td>
                <td>{SURE[a.confidence]}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </TableWrap>
    </details>
  );
}

function MonthTable({ data, noRange }: { data: NetWorthForecast; noRange: boolean }) {
  const notes = data.months.filter((m) => m.toInvestNote);
  return (
    <>
      <details className="panel">
        <summary>Monthly balances, growth and contributions ({data.months.length})</summary>
        <TableWrap>
          <table>
            <caption className="sr-only">Net worth by month</caption>
            <thead>
              <tr>
                <th>Month</th>
                <th className="num">To invest</th>
                <th className="num">Payroll</th>
                <th className="num">Growth</th>
                <th className="num">Cash</th>
                <th className="num">Investments</th>
                <th className="num">Crypto</th>
                <th className="num">Debts</th>
                <th className="num">Net worth</th>
                <th className="num">Range</th>
              </tr>
            </thead>
            <tbody>
              {data.months.map((m) => (
                <tr key={m.month}>
                  <td>{monthLabel(m.month)}</td>
                  <td className="num">
                    {money(m.toInvest)}
                    {m.toInvestNote ? <sup title={m.toInvestNote}> *</sup> : null}
                  </td>
                  <td className="num">{money(m.payroll)}</td>
                  <td className={`num ${sign(m.growth) ?? ""}`}>{money(m.growth)}</td>
                  <td className="num">{money(m.cash)}</td>
                  <td className="num">{money(m.investments)}</td>
                  <td className="num">{money(m.crypto)}</td>
                  <td className="num">{debtCell(m.debtsNote, m.debts)}</td>
                  <td className={`num ${sign(m.netWorth) ?? ""}`}>
                    <b>{money(m.netWorth)}</b>
                  </td>
                  <td className="num">
                    {m.low != null && m.high != null ? `${money(m.low)} to ${money(m.high)}` : "—"}
                  </td>
                </tr>
              ))}
              <tr className="total">
                <td>
                  <b>Total</b>
                </td>
                <td className="num">
                  <b>{money(data.months.reduce((a, m) => a + m.toInvest, 0))}</b>
                </td>
                <td className="num">
                  <b>{money(data.months.reduce((a, m) => a + m.payroll, 0))}</b>
                </td>
                <td className="num">
                  <b>{money(data.months.reduce((a, m) => a + m.growth, 0))}</b>
                </td>
                <td colSpan={6} />
              </tr>
            </tbody>
          </table>
        </TableWrap>
        {noRange && <p className="legend">The range column stays empty until a range is computed.</p>}
      </details>
      {notes.length > 0 && (
        <ul className="legend notes">
          {notes.map((m) => (
            <li key={m.month}>
              * <b>{monthLabel(m.month)}:</b> {m.toInvestNote}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

/** How each method did on past forecasts, best first. Nothing when there are no scores. */
function MethodScores({ learning: l }: { learning: NetWorthLearning }) {
  if (l.scores.length === 0) return null;
  const rows = [...l.scores].sort(
    (a, b) => (a.monthEndWape ?? Number.POSITIVE_INFINITY) - (b.monthEndWape ?? Number.POSITIVE_INFINITY),
  );
  return (
    <>
      <p>
        These scores come from {l.origins === 1 ? "1 past forecast" : `${l.origins} past forecasts`}.
        {l.origins < 12 && " That is a small sample, so read them as a hint."}
      </p>
      <TableWrap>
        <table>
          <caption className="sr-only">How each method did on past forecasts</caption>
          <thead>
            <tr>
              <th>Method</th>
              <th className="num">Month-end miss</th>
              <th className="num">Net miss</th>
              <th className="num">In range</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.method}>
                <td>
                  {methodLabel(r.method)}
                  {r.method === l.champion && <b> (in use)</b>}
                </td>
                <td className="num">{pct(r.monthEndWape, 0)}</td>
                <td className="num">{pct(r.netWape, 0)}</td>
                <td className="num">{pct(r.coverage80, 0)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </TableWrap>
    </>
  );
}

function Learning({ learning: l, firstMonth }: { learning: NetWorthLearning; firstMonth: string | null }) {
  const held = l.misses.filter((m) => m.inside != null);
  const inside = held.filter((m) => m.inside).length;
  const rolledBack = l.history.filter((h) => /roll/i.test(h.action));
  const lastRollback = l.lastDecision != null && /roll/i.test(l.lastDecision.action);
  return (
    <section className="panel learning" aria-labelledby="nw-learning">
      <h3 id="nw-learning">How the forecast is learning</h3>
      <p>
        Method in use: <b>{methodLabel(l.champion)}</b>
        {l.mode === "auto"
          ? " (the forecast may switch method on its own if results improve)"
          : " (you chose it; it never switches)"}
        {l.since ? `, since ${dateLabel(l.since)}` : ""}.
      </p>
      {l.mode !== "auto" && l.advice && <p className="legend">{plainMethods(l.advice)}</p>}
      <p>
        Last decision:{" "}
        {l.lastDecision ? (
          <>
            <b>{dateLabel(l.lastDecision.date)}</b>, {l.lastDecision.action}. {plainMethods(l.lastDecision.why)}
          </>
        ) : l.mode === "auto" ? (
          "none yet. The forecast keeps its method until the evidence is strong enough to switch."
        ) : (
          "none. You chose this method, so the forecast never switches."
        )}
      </p>
      {lastRollback && (
        <p className="banner">
          The forecast went back to its earlier method because the new one did worse on later months.
        </p>
      )}
      {rolledBack.length > 0 && !lastRollback && (
        <p className="legend">
          Rolled back before: {rolledBack.map((h) => `${dateLabel(h.date)} (${h.why})`).join("; ")}
        </p>
      )}
      <details>
        <summary>Past predictions and method scores</summary>
        <MethodScores learning={l} />
        {l.matured === 0 ? (
          <p>
            No prediction has been scored yet. A prediction is scored once its month is over and its bank export is
            imported. The first one can be scored after{" "}
            {firstMonth ? monthLabel(firstMonth) : "the first forecast month"} ends.
          </p>
        ) : (
          <>
            <p>
              Your last {held.length === 1 ? "prediction" : `${held.length} predictions`} against what happened.{" "}
              {held.length > 0 && (
                <>
                  The range held <b>{inside}</b> of <b>{held.length}</b> times.
                </>
              )}
            </p>
            <TableWrap>
              <table>
                <caption className="sr-only">Past predictions against what happened</caption>
                <thead>
                  <tr>
                    <th>Made</th>
                    <th>For</th>
                    <th className="num">Forecast</th>
                    <th className="num">Actual</th>
                    <th className="num">Range</th>
                    <th>Inside the range?</th>
                    <th>What was most wrong</th>
                  </tr>
                </thead>
                <tbody>
                  {l.misses.map((m) => {
                    const w = biggestPart(m);
                    return (
                      <tr key={`${m.made}-${m.month}`}>
                        <td>{dateLabel(m.made)}</td>
                        <td>{monthLabel(m.month)}</td>
                        <td className="num">{money(m.forecast)}</td>
                        <td className="num">{money(m.actual)}</td>
                        <td className="num">
                          {m.low != null && m.high != null ? `${money(m.low)} to ${money(m.high)}` : "—"}
                        </td>
                        <td>{m.inside == null ? "No range" : m.inside ? "Yes, inside" : "No, outside"}</td>
                        <td>{missWords(w.part, w.amount)}</td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </TableWrap>
          </>
        )}
        <p>
          {l.policy ? (
            <>
              Honest test of the learning rule, error on past months (lower is better): switching by the rule{" "}
              <b>{pct(l.policy.loop, 1)}</b>, never switching <b>{pct(l.policy.neverSwitch, 1)}</b>, naive repeat{" "}
              <b>{pct(l.policy.naive, 1)}</b>. Each month the rule only used earlier months to pick.
            </>
          ) : (
            <>Testing the rule against a fixed method needs more than the current {l.origins} past months.</>
          )}
        </p>
      </details>
      <p className="legend">
        Past results only change the cash method and range width. Short price histories cannot predict long-term stock
        or crypto returns.
      </p>
    </section>
  );
}
