import { useContext } from "react";
import { dayLabel, friendlyDates } from "../../../format";
import type { ActionsBlock } from "../../../types";
import { KeptAt } from "../data/parts";

export function Reasons({ why, planB }: { why: string; planB: string }) {
  if (!why && !planB) return null;
  return (
    <dl className="report-reasons">
      {why && (
        <div>
          <dt>Why</dt>
          <dd>{friendlyDates(why)}</dd>
        </div>
      )}
      {planB && (
        <div>
          <dt>Plan B</dt>
          <dd>{friendlyDates(planB)}</dd>
        </div>
      )}
    </dl>
  );
}

/** Show the stale warning even when all actions are later this week. */
export function ActionsList({ block, only }: { block: ActionsBlock; only?: (when: string) => boolean }) {
  const keptAt = useContext(KeptAt);
  const rows = only ? block.rows.filter((r) => only(r.when)) : block.rows;
  const list = (
    <ol className="wt-actions" aria-label={keptAt ? `Actions listed at ${keptAt}` : "Proposed actions"}>
      {rows.map((r) => (
        <li key={`${r.when}-${r.action}`} className="wt-action">
          <div className="wt-action-line">
            <span className="wt-when">{friendlyDates(r.when)}</span>
            <b className="wt-action-text">{friendlyDates(r.action)}</b>
          </div>
          <Reasons why={r.why} planB={r.planB} />
        </li>
      ))}
    </ol>
  );
  return (
    <>
      {block.stale && (
        <p className="banner" role="note">
          {block.asOf ? `These actions were set ${dayLabel(block.asOf)}, not today.` : "These actions have no date."}{" "}
          Ask Claude to refresh them before you act.
        </p>
      )}
      {keptAt && rows.length > 0 && (
        <p className="banner" role="note">
          Listed at {keptAt}. Check again first.
        </p>
      )}
      {rows.length > 0 ? (
        block.stale ? (
          <details className="wt-fold">
            <summary>Earlier proposals · review only</summary>
            {list}
          </details>
        ) : (
          list
        )
      ) : (
        !only && <p className="muted">No proposed action yet.</p>
      )}
    </>
  );
}

/** A short list. More than `cap` entries: the first ones show, and the rest fold under a line that counts them. */
export function ShortList({ items, empty, cap = 6 }: { items: string[]; empty: string; cap?: number }) {
  if (items.length === 0) return <p className="muted">{empty}</p>;
  const shown = items.slice(0, cap);
  const more = items.slice(cap);
  return (
    <>
      <ul className="report-list wt-short">
        {shown.map((t) => (
          <li key={t}>{friendlyDates(t)}</li>
        ))}
      </ul>
      {more.length > 0 && (
        <details className="wt-fold wt-more">
          <summary>{more.length} more</summary>
          <ul className="report-list wt-short">
            {more.map((t) => (
              <li key={t}>{friendlyDates(t)}</li>
            ))}
          </ul>
        </details>
      )}
    </>
  );
}

const words = (s: string) =>
  s
    .toLowerCase()
    .replace(/[^a-z0-9$%.\s]/g, " ")
    .replace(/\.(?=\s|$)/g, " ")
    .split(/\s+/)
    .filter(Boolean)
    .join(" ");

/** Note lines that do not repeat an action. A line is dropped only when it says the same as an action; a line with more words stays, because the extra words can change the meaning. */
export function withoutActions(lines: string[], block: ActionsBlock, only?: (when: string) => boolean): string[] {
  const rows = only ? block.rows.filter((r) => only(r.when)) : block.rows;
  const acts = new Set(rows.map((r) => words(r.action)).filter((a) => a.length >= 8));
  return lines.filter((l) => !acts.has(words(l)));
}
