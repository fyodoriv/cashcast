import { investmentLimit, money, monthLabel } from "../../../format";
import type { ForecastRow, Weekly as WeeklyData } from "../../../types";
import { Block } from "../../reportParts";
import { Answer, type Col, DataTable } from "./parts";

export function ForecastSection({ data, checkWarning }: { data: WeeklyData; checkWarning?: string }) {
  const f = data.forecast;
  const under = (end: number) => f.floor != null && end < f.floor;
  const cols: Col<ForecastRow>[] = [
    { key: "month", label: "Month", text: (r) => monthLabel(r.month), keep: true },
    { key: "net", label: "Net", num: true, text: (r) => money(r.net) },
    { key: "inv", label: "Forecast to invest", num: true, text: (r) => money(r.toInvest) },
    { key: "end", label: "Month end", num: true, text: (r) => money(r.end), cell: (r) => <b>{money(r.end)}</b> },
  ];
  return (
    <Block id="forecast" title="Forecast">
      {checkWarning && (
        <p className="banner" role="note">
          {checkWarning}
        </p>
      )}
      {f.low ? (
        <Answer mark={under(f.low.end) ? "look" : "fine"} asOf={data.numbersAsOf} today={data.today}>
          Lowest month end {money(f.low.end)} in {monthLabel(f.low.month)}
          {under(f.low.end) ? ", under your floor plus margin" : ""}.
        </Answer>
      ) : (
        <Answer mark="look">No forecast yet.</Answer>
      )}
      {f.by && (
        <p className="muted">
          {checkWarning ? "Previous cash limit" : "Cash limit today"} {investmentLimit(f.investToday)}. By{" "}
          {monthLabel(f.by)}: {f.total == null ? "unknown" : money(f.total)}, if the income arrives.
        </p>
      )}
      {f.rows.length > 0 && (
        <DataTable
          rows={f.rows}
          cols={cols}
          max={3}
          label="Forecast by month"
          rowKey={(r) => r.month}
          need={(r) => under(r.end)}
          keepOrder
          more={(n) => (f.floor == null ? `Show ${n} more months` : `Show ${n} more months, above your floor`)}
        />
      )}
      <p>
        <a className="route-link" href="#/forecast">
          Open the full forecast
        </a>
      </p>
    </Block>
  );
}
