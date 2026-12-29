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
  const holds = t.holds?.length ? (
    <>
      {t.holds.some((h) => h.startsWith("Wait for pay · ")) && (
        <p>
          Confirm the deposit is available and the sending account can keep its minimum after the move. Then refresh the
          review.
        </p>
      )}
      <ul className="report-list">
        {t.holds.map((h) => (
          <li key={h}>{friendlyDates(h)}</li>
        ))}
      </ul>
    </>
  ) : null;
  if (!t.rows.length && holds)
    return wrap(
      <>
        <Answer mark="look">{caveat || "Resolve the funding checks before sending money."}</Answer>
        {holds}
      </>,
    );
  if (t.rows.length === 0)
    return wrap(
      caveat ? (
        <Answer mark="look">{caveat}</Answer>
      ) : (
        <Answer mark="fine">No additional transfer scenarios to review.</Answer>
      ),
    );
  const rows = [...t.rows].sort((a, b) => a.by.localeCompare(b.by));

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
      <Answer mark="look" asOf={data.numbersAsOf} today={today}>
        {rows.length} possible {rows.length === 1 ? "move" : "moves"}. Use the payment review above before sending
        anything. These estimates can overlap with autopay.
      </Answer>
      {caveat && <p>{caveat}</p>}
      {holds}
      <DataTable
        rows={rows}
        cols={cols}
        label="Transfer plan"
        max={3}
        rowKey={(r) => `${r.kind}-${r.from}-${r.to}-${r.by}`}
        need={() => false}
        more={(n) => `Show ${n} more estimates`}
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
