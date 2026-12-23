import { dayLabel, friendlyDates } from "../../../format";
import type { ActionsBlock } from "../../../types";

/** The proposed actions as a short list: when, the action in bold, and Why and Plan B folded. */
export function ActionsList({ block, only }: { block: ActionsBlock; only?: (when: string) => boolean }) {
  const rows = only ? block.rows.filter((r) => only(r.when)) : block.rows;
  return (
    <>
      {block.stale && (
        <p className="banner" role="note">
          These actions were set {block.asOf ? dayLabel(block.asOf) : "on no date"}, not today. Ask Claude to refresh
          them before you act.
        </p>
      )}
      {rows.length === 0 ? (
        <p className="muted">No proposed action yet.</p>
      ) : (
        <ol className="wt-actions" aria-label="Proposed actions">
          {rows.map((r) => (
            <li key={`${r.when}-${r.action}`} className="wt-action">
              {r.why || r.planB ? (
                <details className="wt-fold wt-action-more">
                  <summary>
                    <span className="wt-when">{r.when}</span>
                    <b className="wt-action-text">{r.action}</b>
                    <span className="wt-hint">Why and plan B</span>
                  </summary>
                  <dl>
                    {r.why && (
                      <div>
                        <dt>Why</dt>
                        <dd>{r.why}</dd>
                      </div>
                    )}
                    {r.planB && (
                      <div>
                        <dt>Plan B</dt>
                        <dd>{r.planB}</dd>
                      </div>
                    )}
                  </dl>
                </details>
              ) : (
                <div className="wt-action-line">
                  <span className="wt-when">{r.when}</span>
                  <b className="wt-action-text">{r.action}</b>
                </div>
              )}
            </li>
          ))}
        </ol>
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

/** Note lines that do not repeat one of the actions: a line that says the same as an action, or adds only words to it, is dropped. */
export function withoutActions(lines: string[], block: ActionsBlock, only?: (when: string) => boolean): string[] {
  const rows = only ? block.rows.filter((r) => only(r.when)) : block.rows;
  const acts = rows.map((r) => words(r.action)).filter((a) => a.length >= 8);
  return lines.filter((l) => {
    const w = words(l);
    return !acts.some((a) => w === a || w.includes(a));
  });
}
