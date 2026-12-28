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
import { compact, money, monthLabel } from "./format";
import type { ForecastRow, NetWorthMonth } from "./types";

const tooltipStyle = { background: "var(--surface)", border: "1px solid var(--line)", color: "var(--ink)" };
const axisStyle = { stroke: "var(--faint)" };

// Fan chart (Recharts): the forecast month-end cash as a line, inside a shaded
// 80 % range that comes from how far past forecasts missed at the same distance ahead.

export function ForecastFan({ rows, floor }: { rows: ForecastRow[]; floor?: number | null }) {
  const data = rows.map((r) => ({
    month: monthLabel(r.month),
    end: r.end,
    invest: r.toInvest ?? 0,
    range: [r.low ?? r.end, r.high ?? r.end] as [number, number],
  }));
  return (
    <figure
      className="fan"
      aria-label="Month-end cash forecast with an 80 percent range and money to invest each month"
    >
      <ResponsiveContainer width="100%" height={320}>
        <ComposedChart data={data} margin={{ top: 12, right: 12, bottom: 4, left: 4 }}>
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
            width={60}
          />
          <Tooltip
            contentStyle={tooltipStyle}
            itemStyle={{ color: "var(--ink)" }}
            cursor={{ stroke: "var(--muted)" }}
            formatter={(v: number | [number, number], name: string) =>
              Array.isArray(v) ? [`${money(v[0])} to ${money(v[1])}`, "80 % range"] : [money(v), name]
            }
          />
          <Bar dataKey="invest" fill="var(--invest)" name="Forecast to invest" barSize={18} isAnimationActive={false} />
          <Area
            activeDot={{ stroke: "var(--surface)" }}
            dataKey="range"
            stroke="none"
            fill="var(--accent)"
            fillOpacity={0.18}
            name="80 % range"
            isAnimationActive={false}
          />
          <Line
            activeDot={{ stroke: "var(--surface)" }}
            dataKey="end"
            stroke="var(--accent)"
            strokeWidth={2.5}
            dot={{ r: 3, fill: "var(--surface)" }}
            name="Month-end cash"
            isAnimationActive={false}
          />
          {floor != null && <ReferenceLine y={floor} stroke="var(--warn)" strokeDasharray="6 4" />}
          {rows.some((r) => (r.low ?? r.end) < 0) && <ReferenceLine y={0} stroke="var(--neg)" />}
        </ComposedChart>
      </ResponsiveContainer>
    </figure>
  );
}

// Net worth fan: expected line, range band, and the "do nothing" line (dashed, so
// the two lines differ by shape and not by colour alone). The table below holds every number.

export function NetWorthFan({ months }: { months: NetWorthMonth[] }) {
  const data = months.map((m) => ({
    month: monthLabel(m.month),
    expected: m.netWorth,
    doNothing: m.doNothing,
    range: [m.low ?? m.netWorth, m.high ?? m.netWorth] as [number, number],
  }));
  const hasRange = months.some((m) => m.low != null && m.high != null);
  return (
    <figure
      className="fan"
      aria-label="Net worth forecast by month, with a range that is not a guarantee, and a do nothing line. The table below has every number."
    >
      <ResponsiveContainer width="100%" height={320}>
        <ComposedChart data={data} margin={{ top: 12, right: 12, bottom: 4, left: 4 }}>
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
            width={60}
            domain={["auto", "auto"]}
          />
          <Tooltip
            contentStyle={tooltipStyle}
            itemStyle={{ color: "var(--ink)" }}
            cursor={{ stroke: "var(--muted)" }}
            formatter={(v: number | [number, number], name: string) =>
              Array.isArray(v) ? [`${money(v[0])} to ${money(v[1])}`, "Range, not a guarantee"] : [money(v), name]
            }
          />
          {hasRange && (
            <Area
              activeDot={{ stroke: "var(--surface)" }}
              dataKey="range"
              stroke="none"
              fill="var(--accent)"
              fillOpacity={0.18}
              name="Range, not a guarantee"
              isAnimationActive={false}
            />
          )}
          <Line
            activeDot={{ stroke: "var(--surface)" }}
            dataKey="doNothing"
            stroke="var(--muted)"
            strokeWidth={2}
            strokeDasharray="6 4"
            dot={false}
            name="Do nothing"
            isAnimationActive={false}
          />
          <Line
            activeDot={{ stroke: "var(--surface)" }}
            dataKey="expected"
            stroke="var(--accent)"
            strokeWidth={2.5}
            dot={{ r: 3, fill: "var(--surface)" }}
            name="Expected net worth"
            isAnimationActive={false}
          />
        </ComposedChart>
      </ResponsiveContainer>
    </figure>
  );
}
