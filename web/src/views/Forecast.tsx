import type { ReactNode } from "react";
import { ForecastFan } from "../ForecastFan";
import { TableWrap } from "../TableWrap";
import { friendlyDates, investmentLimit, money, monthLabel, pct, sign } from "../format";
import type { Plan } from "../types";
import { NetWorthForecastView } from "./NetWorthForecast";
import type { PlannedMonth } from "./PlanAhead";
import { SectionText } from "./SectionView";
import { usePrintOpen } from "./reportParts";
import "./forecast.css";

function gap(amount: number, floor: number) {
  if (amount === floor) return "at the floor";
  const distance = Math.abs(amount - floor);
  return `${distance < 0.5 ? "less than $1" : money(distance)} ${amount < floor ? "below" : "above"} the floor`;
}

type Props = { plan: Plan; children?: ReactNode; scenario?: PlannedMonth[] };

export function Forecast({ plan, children, scenario }: Props) {
  const thisMonth = plan.today.slice(0, 7);
  const rows = plan.forecast.filter((r) => r.month >= thisMonth);
  const acc = plan.forecastAccuracy;
  const { cash, forecastFloor: floor, lowestMonth: month, lowestMonthEnd: low, investNote } = plan.headline;
  // A missing projection is a gap. Never shift a later balance into an earlier month.
  const nw = plan.netWorthForecast;
  const byMonth = new Map(nw?.status === "ok" ? nw.months.map((m) => [m.month, m]) : []);
  const changes = new Map(scenario?.map((m) => [m.month, m.toInvest]));
  const chartRows = rows.map((r) => ({
    ...r,
    toInvest: investNote ? null : r.toInvest,
    worth: byMonth.get(r.month),
    changed: investNote || r.toInvest == null ? undefined : changes.get(r.month),
  }));
  const hasChange = chartRows.some((r) => r.changed != null);
  const hasWorth = chartRows.some((r) => r.worth);
  const hasInvest = chartRows.some((r) => r.toInvest != null);
  const firstDip = rows.find((row) => row.end < (floor ?? 0));
  const firstNegative = rows.find((row) => row.end < 0);
  usePrintOpen(".cash-forecast details:not([open])");
  // The 80 % range comes from past forecast misses; with too little history there is none to show.
  const hasRange = rows.some((r) => r.low != null && r.high != null);
  return (
    <section className="report cash-forecast">
      <div className="page-head">
        <h2>Balance forecast</h2>
        <p className="lead">
          {rows.length > 0
            ? `Month-end cash for the next ${rows.length} ${rows.length === 1 ? "month" : "months"} as of`
            : "No forecast available as of"}{" "}
          {friendlyDates(plan.today)}.
        </p>
        {rows.length > 0 && low != null && month ? (
          <div className="cash-low">
            <p>
              Lowest month end in <b>{monthLabel(month)}</b>
            </p>
            <strong className={sign(low)}>{money(low)}</strong>
            {floor != null && <b className={low < floor ? "neg" : undefined}>{gap(low, floor)}</b>}
          </div>
        ) : (
          <p className="banner">The lowest month-end balance is unknown. Check the forecast inputs below.</p>
        )}
        {floor != null ? (
          <p>
            Your cash floor plus margin <b>{money(floor)}</b>.
          </p>
        ) : (
          <p className="banner">The cash floor is unknown.</p>
        )}
        {cash && (
          <p>
            Opening cash <b>{money(cash.total)}</b>
            {floor != null && cash.total < floor && <b className="neg"> ({gap(cash.total, floor)})</b>}
            {cash.asOf ? `, oldest balance read ${friendlyDates(cash.asOf)}` : ""}.
          </p>
        )}
        {!cash && <p className="banner">The starting balance is unknown. Check your latest balances.</p>}
        {floor != null && firstDip && (
          <p className="neg">
            First month below the floor is {monthLabel(firstDip.month)}. Cover the gap before investing.
          </p>
        )}
        {firstNegative && <p className="neg">Cash goes below zero in {monthLabel(firstNegative.month)}.</p>}
        <nav className="forecast-links" aria-label="Forecast sections">
          <a className="route-link" href="#/forecast?section=plan">
            Test a spending change
          </a>
          <a className="route-link" href="#/forecast?section=strategy">
            Investment strategy
          </a>
          <a className="route-link" href="#/weekly">
            Weekly report
          </a>
        </nav>
      </div>
      {investNote && <p className="banner">{friendlyDates(investNote)}</p>}
      {rows.length > 0 && rows.every((r) => r.income === 0) && (
        <p className="banner">
          No pay in the forecast yet. Add a bank export that shows pay deposits to your inbox, then run{" "}
          <code>bin/cashcast import</code>.
        </p>
      )}
      {children}
      <div className="panel">
        {rows.length > 0 ? (
          <>
            <ForecastFan
              key={`${plan.user.name}|${hasWorth}|${hasInvest}`}
              rows={chartRows}
              floor={floor}
              doNothingNote={nw?.doNothingNote}
            />
            {hasInvest && (
              <p className="muted">
                Projected investments depend on the forecast income arriving.{" "}
                {!children && (
                  <a className="route-link" href="#/forecast?section=strategy">
                    Check investment holds
                  </a>
                )}
              </p>
            )}
            <p className="muted">
              {hasRange
                ? "The band uses past misses. Actual cash fell inside a band this wide 8 times out of 10."
                : "A likely range appears once there are a few months of history."}
            </p>
            {rows[0].partMonth && (
              <p className="muted">
                The first month counts only what is still ahead of {friendlyDates(rows[0].partMonth.asOf)} (
                {rows[0].partMonth.daysLeft} of {rows[0].partMonth.daysInMonth} days of spending).
              </p>
            )}
            <details>
              <summary>Forecast by month ({rows.length})</summary>
              <TableWrap>
                <table>
                  <caption className="sr-only">Forecast by month in CAD</caption>
                  <thead>
                    <tr>
                      <th>Month</th>
                      <th className="num">Month-end cash</th>
                      {hasWorth && <th className="num">Net worth</th>}
                      <th className="num">To invest</th>
                      {hasChange && <th className="num">After change</th>}
                      <th className="num">Cheques</th>
                      <th className="num">Income</th>
                      <th className="num">Expenses</th>
                      <th className="num">Net</th>
                      {hasRange && <th className="num">Likely range (80 %)</th>}
                    </tr>
                  </thead>
                  <tbody>
                    {chartRows.map((r) => (
                      <tr key={r.month}>
                        <td>
                          {monthLabel(r.month)}
                          {r.partMonth && <span className="muted"> (rest of the month)</span>}
                        </td>
                        <td
                          className={`num ${sign(r.end) ?? (floor != null && r.end < floor ? "low" : "")}`}
                          title={floor != null && r.end < floor ? "under your floor plus margin" : undefined}
                        >
                          <b>{investmentLimit(r.end)}</b>
                        </td>
                        {hasWorth && <td className="num">{investmentLimit(r.worth?.netWorth)}</td>}
                        <td className="num">{investmentLimit(r.toInvest)}</td>
                        {hasChange && <td className="num">{investmentLimit(r.changed)}</td>}
                        <td className="num">{r.paycheques}</td>
                        <td className="num">{money(r.income)}</td>
                        <td className="num">{money(r.expenses)}</td>
                        <td className={`num ${sign(r.net) ?? ""}`}>{money(r.net)}</td>
                        {hasRange && (
                          <td className="num">
                            {r.low != null && r.high != null ? `${money(r.low)} to ${money(r.high)}` : "—"}
                          </td>
                        )}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </TableWrap>
            </details>
            <details className="md-panel" open={Boolean(investNote)}>
              <summary>Forecast inputs and accuracy</summary>
              {acc && (
                <p>
                  Past accuracy was <b>{pct(acc.netQuarterly, 0)}</b> for cash flow over 3 months,{" "}
                  <b>{pct(acc.monthEnd, 0)}</b> for month-end cash and <b>{pct(acc.netMonthly, 0)}</b> for monthly cash
                  flow.
                </p>
              )}
              <SectionText plan={plan} id="forecast" />
            </details>
          </>
        ) : (
          <div className="md-panel">
            <SectionText plan={plan} id="forecast" />
          </div>
        )}
        {nw && <NetWorthForecastView data={nw} />}
      </div>
    </section>
  );
}
