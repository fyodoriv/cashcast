import { useState } from "react";
import {
  Area,
  Bar,
  CartesianGrid,
  ComposedChart,
  Line,
  ReferenceLine,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { compact, investmentLimit, money, monthLabel } from "./format";
import type { ForecastRow, NetWorthMonth } from "./types";

const tooltipStyle = { background: "var(--surface)", border: "1px solid var(--line)", color: "var(--ink)" };
const axisStyle = { stroke: "var(--faint)" };

type Props = {
  rows: (ForecastRow & { worth?: NetWorthMonth; changed?: number })[];
  floor?: number | null;
  doNothingNote?: string | null;
};

export function ForecastFan({ rows, floor, doNothingNote }: Props) {
  // Filters live only in the mounted chart. One shared CAD scale follows the visible series.
  const [hidden, setHidden] = useState<string[]>([]);
  const hasWorth = rows.some((r) => r.worth);
  const hasInvest = rows.some((r) => r.toInvest != null);
  const available = [
    { key: "end", label: "Cash" },
    ...(hasWorth ? [{ key: "worth", label: "Net worth" }] : []),
    ...(hasInvest ? [{ key: "invest", label: "To invest" }] : []),
  ];
  const active = available.filter(({ key }) => !hidden.includes(key));
  const cash = !hidden.includes("end");
  const worth = hasWorth && !hidden.includes("worth");
  const invest = hasInvest && !hidden.includes("invest");
  const changing = invest && rows.some((r) => r.changed != null);
  const compare = worth && !cash && !invest;
  const data = rows.map((r) => ({
    month: monthLabel(r.month),
    end: r.end,
    invest: r.toInvest,
    changed: r.changed ?? null,
    worth: r.worth?.netWorth ?? null,
    doNothing: r.worth?.doNothing ?? null,
    range: r.low != null && r.high != null ? [r.low, r.high] : null,
    worthRange: r.worth?.low != null && r.worth.high != null ? [r.worth.low, r.worth.high] : null,
  }));
  const hasRange = cash && data.some((r) => r.range);
  const hasWorthRange = compare && data.some((r) => r.worthRange);
  const series = [
    cash && "Month-end cash forecast",
    worth && "expected net worth",
    hasRange && "an 80 percent range",
    invest && "money to invest each month",
    changing && "amount to invest after spending changes",
    compare && "cash-only contributions",
    hasWorthRange && "net worth range",
  ].filter(Boolean);
  return (
    <figure className="fan" aria-label={`${series.join(" and ")} (CAD)`}>
      <figcaption>
        <div className="legend forecast-series">
          {available.map(({ key, label }) => {
            const on = !hidden.includes(key);
            return (
              <button
                type="button"
                key={key}
                aria-pressed={on}
                disabled={on && active.length === 1}
                onClick={() => setHidden(on ? [...hidden, key] : hidden.filter((x) => x !== key))}
              >
                <span className={`swatch ${key}`} />
                {label}
              </button>
            );
          })}
        </div>
        <p className="muted">
          CAD · Month-end balances and monthly investment amounts.{" "}
          {available.length > 1 && "Toggle a series to rescale the chart."}
        </p>
      </figcaption>
      <ResponsiveContainer width="100%" height={320}>
        <ComposedChart
          accessibilityLayer
          aria-label="Monthly forecast in CAD. Use left and right arrow keys to compare months."
          data={data}
          margin={{ top: 12, right: 12, bottom: 4, left: 4 }}
        >
          <CartesianGrid stroke="var(--line)" strokeDasharray="3 3" vertical={false} />
          <XAxis
            axisLine={axisStyle}
            tickLine={axisStyle}
            dataKey="month"
            tick={{ fill: "var(--muted)", fontSize: 14 }}
            interval="preserveStartEnd"
          />
          <YAxis
            axisLine={axisStyle}
            tickLine={axisStyle}
            tickFormatter={compact}
            tick={{ fill: "var(--muted)", fontSize: 14 }}
            width={65}
            domain={invest ? [0, "auto"] : ["auto", "auto"]}
          />
          <Tooltip
            contentStyle={tooltipStyle}
            labelFormatter={(label) => `${label} · CAD`}
            itemStyle={{ color: "var(--ink)" }}
            cursor={{ stroke: "var(--muted)" }}
            formatter={(v: number | [number, number], name: string) =>
              Array.isArray(v)
                ? [`${investmentLimit(v[0])} to ${investmentLimit(v[1])}`, name]
                : [investmentLimit(v), name]
            }
          />
          {invest && (
            <Bar
              dataKey="invest"
              fill="var(--invest)"
              name="To invest this month"
              barSize={18}
              isAnimationActive={false}
            />
          )}
          {changing && (
            <Line
              dataKey="changed"
              name="To invest after change"
              stroke="var(--invest)"
              strokeWidth={2.5}
              strokeDasharray="4 3"
              dot={{ r: 3, fill: "var(--surface)" }}
              isAnimationActive={false}
            />
          )}
          {hasRange && (
            <Area
              activeDot={{ stroke: "var(--surface)" }}
              dataKey="range"
              stroke="none"
              fill="var(--accent)"
              fillOpacity={0.18}
              name="Cash range (80 %)"
              isAnimationActive={false}
            />
          )}
          {hasWorthRange && (
            <Area
              dataKey="worthRange"
              stroke="none"
              fill="var(--worth)"
              fillOpacity={0.15}
              name="Net worth range"
              isAnimationActive={false}
            />
          )}
          {compare && (
            <Line
              dataKey="doNothing"
              stroke="var(--muted)"
              strokeWidth={2}
              strokeDasharray="6 4"
              dot={false}
              name="Keep new money in cash"
              isAnimationActive={false}
            />
          )}
          {worth && (
            <Line
              dataKey="worth"
              stroke="var(--worth)"
              strokeWidth={2.5}
              dot={{ r: 3, fill: "var(--worth)" }}
              name="Month-end net worth"
              isAnimationActive={false}
            />
          )}
          {cash && (
            <Line
              dataKey="end"
              stroke="var(--accent)"
              strokeWidth={2.5}
              dot={{ r: 3, fill: "var(--surface)" }}
              name="Month-end cash"
              isAnimationActive={false}
            />
          )}
          {cash && floor != null && <ReferenceLine y={floor} stroke="var(--warn)" strokeDasharray="6 4" />}
          <ReferenceLine y={0} stroke="var(--faint)" />
        </ComposedChart>
      </ResponsiveContainer>
      <div className="legend">
        {changing && (
          <span>
            <span className="swatch base changed" />
            To invest after change. Cash and net worth show the saved forecast.
          </span>
        )}
        {cash && floor != null && (
          <span>
            <span className="swatch floor" />
            Floor plus margin {money(floor)}
          </span>
        )}
        {hasRange && (
          <span>
            <span className="swatch range" />
            80 % cash range
          </span>
        )}
        {hasWorthRange && (
          <span>
            <span className="swatch worth range" />
            Net worth range
          </span>
        )}
        {compare && (
          <span>
            <span className="swatch base" />
            {doNothingNote ?? "New money kept as cash."}
          </span>
        )}
      </div>
    </figure>
  );
}
