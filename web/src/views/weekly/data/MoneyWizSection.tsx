import { dayLabel, friendlyDates } from "../../../format";
import type { AccountRow, SyncStatus, Weekly as WeeklyData } from "../../../types";
import { Block } from "../../reportParts";
import { Answer, type Col, DataTable, Dated, ageDays, ageWords } from "./parts";

const STALE_DAYS = 7;
const MONTHLY_STALE_DAYS = 35;

const limitOf = (r: AccountRow) => (r.monthly ? MONTHLY_STALE_DAYS : STALE_DAYS);

/** The count of rows that need a category decision, from the same status check as the top. */
function categoryCount(status: SyncStatus | null): { n: number | null; link: string } | null {
  const c = status?.checks.find((x) => x.id === "category-decisions");
  if (!c) return null;
  const n = Number.parseInt(c.value, 10);
  return { n: c.state === "unknown" || Number.isNaN(n) ? null : n, link: c.link ?? "/#/fixcategories" };
}

export function MoneyWizSection({ data }: { data: WeeklyData }) {
  const m = data.moneywiz;
  const today = data.today;
  if (m.error)
    return (
      <Block id="moneywiz" title="MoneyWiz">
        <Answer mark="blocked">Bank sync not read: {friendlyDates(m.error)}</Answer>
      </Block>
    );
  const rows = m.rows ?? [];
  const stale = (r: AccountRow) => r.lastDay != null && ageDays(r.lastDay, today) > limitOf(r);
  const need = (r: AccountRow) => !!r.off || stale(r);
  const good = rows.filter((r) => !need(r)).length;
  const cat = categoryCount(data.status);
  const toAdd = m.toAdd ?? 0;
  const look = good < rows.length || toAdd > 0 || (cat?.n ?? 0) > 0 || rows.length === 0;
  const lastText = (r: AccountRow, iso: string) => {
    const days = ageDays(iso, today);
    return days > limitOf(r) ? `${dayLabel(iso)}, old, ${ageWords(days)}` : dayLabel(iso);
  };
  const cols: Col<AccountRow>[] = [
    { key: "account", label: "Account", text: (r) => r.account, keep: true },
    { key: "mw", label: "MoneyWiz", num: true, text: (r) => r.moneywiz ?? "—" },
    { key: "bank", label: "Bank", num: true, text: (r) => r.bank ?? "—" },
    {
      key: "diff",
      label: "Difference",
      num: true,
      text: (r) => r.difference ?? "—",
      cell: (r) => (r.off ? <b>{r.difference ?? "—"}</b> : (r.difference ?? "—")),
    },
    {
      key: "last",
      label: "Last export",
      text: (r) => (r.lastDay ? lastText(r, r.lastDay) : "—"),
      cell: (r) => (r.lastDay ? <Dated iso={r.lastDay} today={today} after={limitOf(r)} /> : "—"),
    },
  ];
  return (
    <Block id="moneywiz" title="MoneyWiz">
      <Answer mark={look ? "look" : "fine"}>
        {rows.length === 0
          ? "No MoneyWiz account was read."
          : `${good} of ${rows.length} accounts match the bank and are up to date`}
        {toAdd > 0 ? `; ${toAdd} ${toAdd === 1 ? "row" : "rows"} to add` : ""}.
      </Answer>
      {m.coverage && (
        <p className="muted">
          {m.coverage.percent} % of MoneyWiz rows since {dayLabel(m.coverage.since)} have a bank row.
        </p>
      )}
      {cat &&
        (cat.n === null ? (
          <p className="muted">The category count was not read.</p>
        ) : cat.n === 0 ? (
          <p className="muted">No item needs a category decision.</p>
        ) : (
          <p>
            <a className="route-link" href={cat.link}>
              {cat.n} {cat.n === 1 ? "item needs" : "items need"} a category decision
            </a>{" "}
            in Fix categories.
          </p>
        ))}
      {rows.length > 0 && (
        <DataTable
          rows={rows}
          cols={cols}
          label="MoneyWiz accounts against the bank"
          rowKey={(r) => r.account}
          need={need}
          calm
          more={(n, all) => (all ? `Show all ${n} accounts, all match` : `Show ${n} more, all match`)}
        />
      )}
    </Block>
  );
}
