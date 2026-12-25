import { dayLabel, friendlyDates } from "../../../format";
import type { TransferRow, Weekly as WeeklyData } from "../../../types";
import { Block } from "../../reportParts";
import { Answer, type Col, DataTable, Fold, firstSentence } from "./parts";

export function TransfersSection({ data }: { data: WeeklyData }) {
  const t = data.transfers;
  const today = data.today;
  const wrap = (children: React.ReactNode) => (
    <Block id="transfers" title="Transfer plan">
      {children}
    </Block>
  );
  if (t.error) return wrap(<Answer mark="blocked">Transfer plan not read: {friendlyDates(t.error)}</Answer>);
  if (t.notRead) return wrap(<Answer mark="look">{t.notRead}</Answer>);
  // The reason sits under headings of the full plan, which this page lacks.
  const caveat = t.caveat?.replace(/ See "[^.]*" below\.$/, "");
  if (t.rows.length === 0)
    return wrap(
      caveat ? <Answer mark="look">{caveat}</Answer> : <Answer mark="fine">No transfer is needed today.</Answer>,
    );
  const rows = [...t.rows].sort((a, b) => a.by.localeCompare(b.by));
  const due = rows.filter((r) => r.by <= today).length;
  const longer = rows.filter((r) => firstSentence(r.why)[1]);
  const cols: Col<TransferRow>[] = [
    { key: "from", label: "From", text: (r) => r.from },
    { key: "to", label: "To", text: (r) => r.to, keep: true },
    { key: "amount", label: "Amount", num: true, text: (r) => r.amount, cell: (r) => <b>{r.amount}</b> },
    { key: "by", label: "By", text: (r) => dayLabel(r.by) },
    { key: "why", label: "Why", text: (r) => firstSentence(r.why)[0] },
  ];
  return wrap(
    <>
      <Answer mark="todo" asOf={data.numbersAsOf} today={today}>
        {rows.length} {rows.length === 1 ? "move" : "moves"} to make{due > 0 ? `, ${due} due now` : ""}.
      </Answer>
      {caveat && <p>{caveat}</p>}
      <DataTable
        rows={rows}
        cols={cols}
        label="Transfer plan"
        max={3}
        rowKey={(r) => `${r.kind}-${r.from}-${r.to}-${r.by}`}
        need={(r) => r.by <= today}
        more={(n) => `Show ${n} more, none due yet`}
      />
      {longer.length > 0 && (
        <Fold summary="Full reasons">
          <ul className="report-list">
            {longer.map((r) => (
              <li key={`${r.kind}-${r.from}-${r.to}-${r.by}`}>
                <b>{r.to}:</b> {r.why}
              </li>
            ))}
          </ul>
        </Fold>
      )}
    </>,
  );
}
