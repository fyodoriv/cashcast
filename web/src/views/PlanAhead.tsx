import { useState } from "react";
import { Chart } from "../Chart";
import { TaskList } from "../Tasks";
import { friendlyDates, investmentLimit, money, monthLabel, monthOf } from "../format";
import type { ForecastRow, Plan, PlanTask } from "../types";

import "./forecast.css";

export interface WhatIf {
  spendingChange: number; // -0.3 … +0.3 of monthly expenses
  oneOff: number; // a one-off cost (or, if negative, income)
  oneOffMonth: string; // YYYY-MM
}

export interface PlannedMonth extends Pick<ForecastRow, "month" | "income" | "expenses"> {
  toInvest: number;
  headroom: number;
  baseline: number;
}

/** Add back the original investments to recover each balance before investing.
 * Keep cents until the display step so even a small shortfall survives. */
export function applyWhatIf(rows: ForecastRow[], w: WhatIf, floor?: number | null) {
  let invested = 0;
  let extraCost = 0;
  const months: PlannedMonth[] = rows.map((r) => {
    const once = r.month === w.oneOffMonth ? w.oneOff : 0;
    const delta = Math.round(r.expenses * w.spendingChange * 100);
    invested += Math.round((r.toInvest ?? 0) * 100);
    extraCost += delta + Math.round(once * 100);
    const baseline = invested + Math.round((r.end - (floor ?? r.end)) * 100);
    return {
      month: r.month,
      toInvest: 0,
      income: r.income - Math.min(0, once),
      expenses: r.expenses + delta / 100 + Math.max(0, once),
      baseline: baseline / 100,
      headroom: (baseline - extraCost) / 100,
    };
  });

  // Match the engine's second pass. Reserve later bills on both lines, but
  // show a negative gap only in the month when cash actually runs short.
  for (let i = months.length - 2; i >= 0; i--) {
    const current = months[i];
    const next = months[i + 1];
    current.headroom = Math.min(current.headroom, Math.max(0, next.headroom));
    current.baseline = Math.min(current.baseline, Math.max(0, next.baseline));
  }
  let allocated = 0;
  for (const month of months) {
    const cumulative = Math.max(0, Math.round(month.headroom * 100));
    month.toInvest = (cumulative - allocated) / 100;
    allocated = cumulative;
  }
  const firstShortfall = months.find((m) => m.headroom < 0)?.month ?? null;
  return { months, canInvest: allocated / 100, firstShortfall };
}

export function PlanAhead({ plan }: { plan: Plan }) {
  const rows = plan.forecast.filter((row) => row.month >= monthOf(plan.today));
  const first = rows[0]?.month ?? monthOf(plan.today);
  const defaults = { spendingChange: 0, oneOff: 0, oneOffMonth: first };
  const [w, setW] = useState<WhatIf>(defaults);
  const { investNote, investToday, forecastFloor } = plan.headline;
  const known =
    !investNote && Number.isFinite(investToday) && forecastFloor != null && rows.every((r) => r.toInvest != null);
  const floor = plan.headline.investmentFloor ?? forecastFloor;
  const result = applyWhatIf(rows, w, floor);
  const short = result.months.find((m) => m.month === result.firstShortfall);
  const firstNegative = rows.find((row) => row.end < 0);
  const base = Math.max(0, result.months.at(-1)?.baseline ?? 0);
  const changed = w.spendingChange !== 0 || w.oneOff !== 0;
  const byMonth = new Map<string, PlanTask[]>();
  const undated: PlanTask[] = [];
  for (const t of plan.tasks) {
    if (!t.due) undated.push(t);
    else byMonth.set(monthOf(t.due), [...(byMonth.get(monthOf(t.due)) ?? []), t]);
  }
  const covered = new Set(rows.map((row) => row.month));
  const outside = [...byMonth.keys()].filter((month) => !covered.has(month)).sort();
  const diff = Math.round(result.canInvest) - Math.round(base);
  // Round cumulative totals so the displayed whole dollars also add up.
  const monthly = result.months.map((month, i) => {
    const previous = result.months[i - 1]?.headroom ?? 0;
    return Math.round(Math.max(0, month.headroom)) - Math.round(Math.max(0, previous));
  });
  return (
    <section className="scenario">
      <div className="page-head">
        <h2>Plan ahead</h2>
        <a className="route-link" href="#/forecast">
          Open forecast
        </a>
        <p className="lead">Try a spending change. Your saved forecast and tasks stay the same.</p>
        <p>
          Cash limit today <strong>{investNote ? "unknown" : investmentLimit(investToday)}</strong> as of{" "}
          {friendlyDates(plan.today)}. This stays fixed.{" "}
          <a className="route-link" href="#/strategy">
            Check investment holds
          </a>{" "}
          before acting.
        </p>
      </div>
      {investNote && <p className="banner">{friendlyDates(investNote)}</p>}
      {forecastFloor == null && <p className="banner">The cash floor is unknown. A shortfall cannot be ruled out.</p>}
      {firstNegative && (
        <p className="banner">
          The original forecast goes below zero in {monthLabel(firstNegative.month)}. Cover this gap before investing.
        </p>
      )}
      {rows.length > 0 && rows.every((row) => row.income === 0) && (
        <p className="banner">No pay is included in this forecast.</p>
      )}
      {rows.length > 0 && (
        <fieldset className="whatif">
          <legend>Spending scenario</legend>
          <label>
            Monthly spending{" "}
            <b className="num">
              {w.spendingChange >= 0 ? "+" : ""}
              {Math.round(w.spendingChange * 100)}%
            </b>
            <input
              type="range"
              min={-30}
              max={30}
              step={5}
              value={Math.round(w.spendingChange * 100)}
              onChange={(e) => setW({ ...w, spendingChange: Number(e.target.value) / 100 })}
              aria-label="monthly spending change"
            />
          </label>
          <label>
            One-off cost
            <input
              type="number"
              step="0.01"
              value={w.oneOff}
              onChange={(e) => setW({ ...w, oneOff: Number(e.target.value) || 0 })}
              aria-label="one-off cost"
            />
          </label>
          <label>
            Month
            <select
              value={w.oneOffMonth}
              onChange={(e) => setW({ ...w, oneOffMonth: e.target.value })}
              aria-label="one-off month"
            >
              {rows.map((r) => (
                <option key={r.month} value={r.month}>
                  {monthLabel(r.month)}
                </option>
              ))}
            </select>
          </label>
          {changed && (
            <button type="button" className="link" onClick={() => setW(defaults)}>
              Reset
            </button>
          )}
          <p className="muted">Use a negative cost for extra income.</p>
          <output className="whatif-result" aria-live="polite">
            <span>{changed ? "Scenario" : "Current forecast"}</span>
            <span>
              Forecast to invest by {monthLabel(rows[rows.length - 1].month)} over {rows.length}{" "}
              {rows.length === 1 ? "month" : "months"} if the income arrives
            </span>
            <strong>{known ? money(result.canInvest) : "unknown"}</strong>
            {changed && known && (
              <span>
                Without changes <b>{money(base)}</b>
                {diff !== 0 && (
                  <span className={`delta${diff > 0 ? " up" : ""}`}>
                    {money(Math.abs(diff))} {diff > 0 ? "more" : "less"}
                  </span>
                )}
              </span>
            )}
            {known && short && (
              <span className="neg">
                {monthLabel(short.month)} is {short.headroom > -0.5 ? "less than $1" : money(-short.headroom)} short of
                the plan. Cover the gap before investing.
              </span>
            )}
            {!known && <span>Check missing amounts in the forecast before investing.</span>}
          </output>
        </fieldset>
      )}
      {known && rows.length > 0 && (
        <div className="panel">
          <div className="panel-head">
            <h3>Room to invest so far</h3>
          </div>
          <p className="muted">
            The cash floor plus margin is {money(forecastFloor)}.{" "}
            {floor !== forecastFloor && <>Including protected cash, the plan keeps {money(floor)} before investing. </>}
            Both the chart and monthly estimates set aside money for later costs.
          </p>
          <Chart
            months={result.months.map((m) => m.month)}
            line={result.months.map((m) => m.headroom)}
            base={changed ? result.months.map((m) => m.baseline) : undefined}
            markers={result.months.map((m) => (byMonth.get(m.month) ?? []).length > 0)}
            label="Cumulative room to invest and months with tasks"
            height={190}
            tooltip={(i) => {
              const m = result.months[i];
              const n = (byMonth.get(m.month) ?? []).length;
              return (
                <>
                  <b>{monthLabel(m.month)}</b>
                  Room so far {money(m.headroom)}
                  {changed && (
                    <>
                      <br />
                      Without the change {money(m.baseline)}
                    </>
                  )}
                  {n > 0 && (
                    <>
                      <br />
                      {n} {n === 1 ? "task" : "tasks"}
                    </>
                  )}
                </>
              );
            }}
          />
          <p className="legend">
            <span>
              <span className="swatch end" />
              room so far{short ? " (red shows a shortfall)" : ""}
            </span>
            {changed && (
              <span>
                <span className="swatch base" />
                without the change
              </span>
            )}
            <span>
              <span className="swatch task" />
              month with existing tasks
            </span>
          </p>
        </div>
      )}
      {rows.length > 0 && (
        <div className="page-head">
          <h3>{changed ? "Scenario by month" : "Forecast by month"}</h3>
          <p className="muted">Tasks and dates come from the original plan.</p>
        </div>
      )}
      {rows.length === 0 && (
        <p className="banner">No forecast yet. Add exports to your inbox and run bin/cashcast import.</p>
      )}
      {outside.length > 0 && (
        <div className="panel">
          <h3>{rows.length ? "Tasks outside the forecast" : "Scheduled tasks"}</h3>
          {outside.map((month) => (
            <div key={month}>
              <b>{monthLabel(month)}</b>
              <TaskList tasks={byMonth.get(month) ?? []} today={plan.today} />
            </div>
          ))}
        </div>
      )}
      <ol className="timeline">
        {result.months.map((m, i) => {
          const tasks = byMonth.get(m.month) ?? [];
          const cls = [known && m.headroom < 0 ? "short" : "", tasks.length === 0 ? "quiet" : ""]
            .filter(Boolean)
            .join(" ");
          return (
            <li key={m.month} className={cls || undefined}>
              <div className="tl-head">
                <h3>{monthLabel(m.month)}</h3>
                <span className="tl-figures">
                  <span className="tl-in">
                    in <b>{money(m.income)}</b>
                  </span>
                  <span className="tl-out">
                    out <b>{money(m.expenses)}</b>
                  </span>
                  <span className="tl-invest">
                    to invest <b>{known ? money(monthly[i]) : "unknown"}</b>
                  </span>
                </span>
              </div>
              {tasks.length > 0 && (
                <div className="tl-tasks">
                  <TaskList tasks={tasks} today={plan.today} />
                </div>
              )}
            </li>
          );
        })}
      </ol>
      {undated.length > 0 && (
        <div className="panel">
          <h3>When the date is known</h3>
          <TaskList tasks={undated} today={plan.today} />
        </div>
      )}
    </section>
  );
}
