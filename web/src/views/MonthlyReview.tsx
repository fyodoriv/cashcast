import { weekdayLabel } from "../format";
import { Markdown } from "../markdown";
import type { Plan } from "../types";
import { sessionMarkdown } from "./sessionMarkdown";

// Match the engine's step names, never their positions. A new or malformed
// checklist falls back to the source text so no signal or new step is lost.
const evidence: Record<string, [string, string]> = {
  Import: ["banksync", "Bank sync"],
  Statements: ["credit", "Card targets"],
  "Bank minimums": ["alternatives", "Account fees"],
  "Rent charges": ["cashback", "Rent limits"],
  "Credit scores": ["credit", "Credit"],
  "Cash sweep": ["strategy", "Investment checks"],
  "Cash back": ["cashback", "Card rewards"],
  Budget: ["budget", "Budget"],
};

export function MonthlyReview({ plan }: { plan: Plan }) {
  const source = plan.sections.find((s) => s.id === "review");
  const text = sessionMarkdown("review", source?.markdown ?? "");
  const rows = [...text.matchAll(/^\d+\. ([^:\n]+): (.+)$/gm)];
  const names = new Set(rows.map((row) => row[1]));
  const known =
    Object.keys(evidence).every((name) => names.has(name)) &&
    rows.length === names.size &&
    names.size === Object.keys(evidence).length;
  const date = plan.headline.nextReview;
  const rest = text.replace(/^\d+\. [^:\n]+: .+$/gm, "").replace(/^Next review: \*\*[^\n]*\*\*\.$/m, date ? "" : "$&");
  return (
    <section className="monthly">
      <div className="page-head">
        <h2>Monthly review</h2>
        {date && (
          <span className="review-date">
            Next review <time dateTime={date}>{weekdayLabel(date)}</time>
          </span>
        )}
        <p className="lead">
          Check last month’s records, then review what you can set aside. Opening a step makes no changes.
        </p>
      </div>
      {!source ? (
        <p className="banner">Monthly checks are unavailable. Refresh the plan before starting.</p>
      ) : !known ? (
        <article className="panel">
          <Markdown text={text} skipTitle lift={1} />
        </article>
      ) : (
        <>
          {rest.replace(/^## .*$/m, "").trim() && (
            <div className="banner">
              <Markdown text={rest} skipTitle lift={1} />
            </div>
          )}
          <ol className="review-list" aria-label="Monthly checks">
            {rows.map(([, name, line]) => {
              const [id, label] = evidence[name];
              return (
                <li key={name}>
                  <div>
                    <h3>{name}</h3>
                    <Markdown text={line.replace(/^[a-z]/, (letter) => letter.toUpperCase())} />
                  </div>
                  <a className="route-link" href={`#/${id}`}>
                    {label}
                  </a>
                </li>
              );
            })}
          </ol>
        </>
      )}
      <div className="review-links" aria-label="Related reviews">
        <a className="route-link" href="#/weekly">
          Weekly checks
        </a>
        <a className="route-link" href="#/fixcategories">
          Fix categories
        </a>
        <a className="route-link" href="#/forecast">
          Cash forecast
        </a>
      </div>
    </section>
  );
}
