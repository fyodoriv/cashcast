import { money, pct } from "../../../format";
import type { Weekly as WeeklyData } from "../../../types";
import { Block } from "../../reportParts";
import { Answer, type Col, DataTable } from "./parts";

type Route = NonNullable<WeeklyData["cards"]>["routes"][number];

export function CardsSection({ data }: { data: WeeklyData }) {
  const c = data.cards;
  if (!c)
    return (
      <Block id="cards" title="Cards">
        <Answer mark="look">No card plan yet.</Answer>
      </Block>
    );
  const routes = [...c.routes].sort((a, b) => b.amount - a.amount);
  const fees = c.cardFees + c.serviceFees + c.membershipFees;
  const cols: Col<Route>[] = [
    { key: "cat", label: "Category", text: (r) => r.category, keep: true },
    { key: "card", label: "Card", text: (r) => r.card },
    { key: "amt", label: "A year", num: true, text: (r) => money(r.amount) },
    { key: "rate", label: "Rate", num: true, text: (r) => pct(r.rate, 1) },
  ];
  return (
    <Block id="cards" title="Cards">
      <Answer mark="fine" asOf={data.numbersAsOf} today={data.today}>
        {routes.length} spending {routes.length === 1 ? "category" : "categories"} routed; {money(c.net)} a year after{" "}
        {money(fees)} in fees.
      </Answer>
      {routes.length > 0 && (
        <DataTable
          rows={routes}
          cols={cols}
          max={3}
          label="Card for each spending category"
          rowKey={(r) => `${r.category}-${r.card}`}
          more={(n) => `Show ${n} more, smaller categories`}
        />
      )}
    </Block>
  );
}
