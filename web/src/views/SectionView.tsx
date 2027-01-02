import { Markdown } from "../markdown";
import type { Plan } from "../types";
import { clock } from "./Weekly";
import { sessionMarkdown } from "./sessionMarkdown";

export function SectionText({ plan, id, lift = 0 }: { plan: Plan; id: string; lift?: number }) {
  const s = plan.sections.find((x) => x.id === id);
  if (!s) return <p className="muted">This section has no data yet.</p>;
  return <Markdown text={sessionMarkdown(id, s.markdown, plan.headline)} skipTitle lift={lift} />;
}

const next: Record<string, [string, string, string]> = {
  net_total: ["What do you own after debts, and what could change that total?", "forecast", "See the forecast"],
  cashback: ["Which card earns the most for each kind of purchase?", "credit", "Check card targets"],
  credit: ["How close are your cards to their targets?", "weekly", "Check balances"],
  reserve: [
    "How much cash do you need to keep for later bills?",
    "forecast?section=strategy",
    "Check investment holds",
  ],
  tax: ["Which tax estimates need a closer look?", "holdings", "Review holdings"],
  payments: ["Which payments are coming up?", "budget", "Compare with budget"],
  budget: ["Where has spending moved away from your budget?", "fixcategories", "Check category decisions"],
  alternatives: ["Which changes could save you money?", "payments", "Review payments"],
};

/** Keep related evidence with each decision and avoid a second full strategy page. */
export function SectionView({ plan, title, ids }: { plan: Plan; title: string; ids: string[] }) {
  const related = next[ids[0]];
  return (
    <section>
      <div className="page-head">
        <h2>{title}</h2>
        {plan.readAt && <p className="muted">Read at {clock(plan.readAt)}</p>}
        {related && (
          <>
            <p className="lead">{related[0]}</p>
            <a className="route-link" href={`#/${related[1]}`}>
              {related[2]}
            </a>
          </>
        )}
      </div>
      {ids.map((id) => {
        const s = plan.sections.find((x) => x.id === id);
        const content = <SectionText plan={plan} id={id} lift={ids.length > 1 ? 0 : 1} />;
        if (id === "invest" || id === "invest_plan") {
          return (
            <details className="panel print-detail" key={id}>
              <summary>{s?.title ?? id}</summary>
              {id === "invest_plan" && (
                <p className="banner">
                  These comparisons use the reserve surplus. Check the forecast limit and current holds before you act.
                </p>
              )}
              {content}
            </details>
          );
        }
        return (
          <article key={id} className="panel">
            {ids.length > 1 && <h3>{s?.title ?? id}</h3>}
            {content}
          </article>
        );
      })}
    </section>
  );
}
