import { ForecastFan } from "../ForecastFan";
import { TableWrap } from "../TableWrap";
import { friendlyDates, money, monthLabel, pct, sign } from "../format";
import type { Plan } from "../types";
import { NetWorthForecastView } from "./NetWorthForecast";
import { SectionText } from "./SectionView";
import { usePrintOpen } from "./reportParts";
import "./forecast.css";

function gap(amount: number, floor: number) {
  if (amount === floor) return "at the floor";
  const distance = Math.abs(amount - floor);
  return `${distance < 0.5 ? "less than $1" : money(distance)} ${amount < floor ? "below" : "above"} the floor`;
}

export function Forecast({ plan }: { plan: Plan }) {
  const thisMonth = plan.today.slice(0, 7);
  const rows = plan.forecast.filter((r) => r.month >= thisMonth);
  const acc = plan.forecastAccuracy;
  const { cash, forecastFloor: floor, lowestMonth: month, lowestMonthEnd: low, investNote } = plan.headline;
  const chartRows = investNote ? rows.map((row) => ({ ...row, toInvest: null })) : rows;
  const firstDip = rows.find((row) => row.end < (floor ?? 0));
  const firstNegative = rows.find((row) => row.end < 0);
  usePrintOpen();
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
        <div className="forecast-links">
          <a className="route-link" href="#/plan">
            Test a spending change
          </a>
          {plan.netWorthForecast && (
            <button
              type="button"
              className="link"
              aria-controls="net-worth-forecast"
              onClick={() => {
                const heading = document.getElementById("net-worth-forecast");
                heading?.focus({ preventScroll: true });
                heading?.scrollIntoView?.({ block: "start" });
              }}
            >
              Net worth by month
            </button>
          )}
          <a className="route-link" href="#/weekly">
            Weekly report
          </a>
        </div>
      </div>
      {investNote && <p className="banner">{friendlyDates(investNote)}</p>}
      {rows.length > 0 && rows.every((r) => r.income === 0) && (
        <p className="banner">
          No pay in the forecast yet. Add a bank export that shows pay deposits to your inbox, then run{" "}
          <code>bin/cashcast import</code>.
        </p>
      )}
      {rows.length > 0 && (
        <div className="panel">
          <ForecastFan rows={chartRows} floor={floor} />
          <p className="legend">
            <span>
              <span className="swatch end" />
              month-end cash
            </span>
            {hasRange && (
              <span>
                <span className="swatch range" />
                80 % range
              </span>
            )}
            {chartRows.some((r) => r.toInvest != null) && (
              <span>
                <span className="swatch invest" />
                to invest
              </span>
            )}
            {floor != null && (
              <span>
                <span className="swatch floor" />
                floor plus margin {money(floor)}
              </span>
            )}
          </p>
          {chartRows.some((r) => r.toInvest != null) && (
            <p className="muted">
              Projected investments depend on the forecast income arriving.{" "}
              <a className="route-link" href="#/strategy">
                Check investment holds
              </a>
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
            <summary>Cash by month ({rows.length})</summary>
            <TableWrap>
              <table>
                <caption className="sr-only">Cash by month</caption>
                <thead>
                  <tr>
                    <th>Month</th>
                    <th className="num">Cheques</th>
                    <th className="num">Income</th>
                    <th className="num">Expenses</th>
                    <th className="num">Net</th>
                    <th className="num">Forecast to invest</th>
                    <th className="num">Month end</th>
                    {hasRange && <th className="num">Likely range (80 %)</th>}
                  </tr>
                </thead>
                <tbody>
                  {rows.map((r) => (
                    <tr key={r.month}>
                      <td>
                        {monthLabel(r.month)}
                        {r.partMonth && <span className="muted"> (rest of the month)</span>}
                      </td>
                      <td className="num">{r.paycheques}</td>
                      <td className="num">{money(r.income)}</td>
                      <td className="num">{money(r.expenses)}</td>
                      <td className={`num ${sign(r.net) ?? ""}`}>{money(r.net)}</td>
                      <td className="num">{investNote || r.toInvest == null ? "unknown" : money(r.toInvest)}</td>
                      <td
                        className={`num ${sign(r.end) ?? (floor != null && r.end < floor ? "low" : "")}`}
                        title={floor != null && r.end < floor ? "under your floor plus margin" : undefined}
                      >
                        <b>{money(r.end)}</b>
                      </td>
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
        </div>
      )}
      {rows.length === 0 && (
        <div className="panel md-panel">
          <SectionText plan={plan} id="forecast" />
        </div>
      )}
      {plan.netWorthForecast && <NetWorthForecastView data={plan.netWorthForecast} />}
    </section>
  );
}
