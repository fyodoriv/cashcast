import { friendlyDates } from "../../../format";
import type { Weekly as WeeklyData } from "../../../types";
import { Block } from "../../reportParts";
import { Answer, type Col, DataTable } from "./parts";

const GOOD = "counts every row";
const NUMBER = /^-?\$?[\d,.]+( \+ rollover)?$/;

export function BudgetsSection({ data }: { data: WeeklyData }) {
  const b = data.budgets;
  if (b.error)
    return (
      <Block id="budgets" title="Budgets">
        <Answer mark="blocked">Budgets not read: {friendlyDates(b.error)}</Answer>
      </Block>
    );
  const rows = b.rows ?? [];
  if (rows.length === 0)
    return (
      <Block id="budgets" title="Budgets">
        <Answer mark="fine">{b.empty ?? "MoneyWiz holds no budget."}</Answer>
      </Block>
    );
  const heads = b.headers ?? [];
  const last = (r: string[]) => r[r.length - 1] ?? "";
  const need = (r: string[]) => last(r) !== GOOD;
  const good = rows.filter((r) => !need(r)).length;
  const notes = b.notes ?? [];
  const cols: Col<string[]>[] = heads.map((h, i) => ({
    key: `${i}-${h}`,
    label: h,
    num: i > 0 && rows.every((r) => NUMBER.test(r[i] ?? "")),
    keep: i === 0,
    quiet: i === heads.length - 1,
    text: (r) => friendlyDates(r[i] ?? ""),
  }));
  return (
    <Block id="budgets" title="Budgets">
      <Answer mark={good === rows.length ? "fine" : "look"} asOf={data.numbersAsOf} today={data.today}>
        {good} of {rows.length} count every row.
      </Answer>
      {notes.length > 0 && (
        <>
          <h4>To fix in MoneyWiz</h4>
          <ul className="report-list">
            {notes.map((n) => (
              <li key={n}>{n}</li>
            ))}
          </ul>
        </>
      )}
      <DataTable
        rows={rows}
        cols={cols}
        label="Budgets check"
        rowKey={(r) => r[0]}
        need={need}
        calm
        more={(n, all) => (all ? `Show all ${n}, all count every row` : `Show ${n} more, all count every row`)}
      />
    </Block>
  );
}
