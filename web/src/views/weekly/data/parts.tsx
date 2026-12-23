import { type ReactNode, createContext, useContext, useEffect, useRef } from "react";
import { TableWrap } from "../../../TableWrap";
import { dayLabel } from "../../../format";

/** The three marks of a section: a shape and a word, never colour alone. */
export type MarkKind = "fine" | "todo" | "look" | "blocked";

const MARKS: Record<MarkKind, [string, string]> = {
  fine: ["✓", "Fine"],
  todo: ["●", "To do"],
  look: ["▲", "Look at this"],
  blocked: ["■", "Blocked"],
};

export function Mark({ kind }: { kind: MarkKind }) {
  const [shape, word] = MARKS[kind];
  return (
    <span className={`wd-mark wd-mark-${kind}`}>
      <span aria-hidden="true">{shape}</span> {word}
    </span>
  );
}

/** Whole calendar days from `iso` to `today` (both YYYY-MM-DD). */
export function ageDays(iso: string, today: string): number {
  const at = (s: string) => {
    const [y, m, d] = s.split("-").map(Number);
    return Date.UTC(y, m - 1, d);
  };
  return Math.round((at(today) - at(iso)) / 86_400_000);
}

/** An age in plain words: "today", "1 day", "19 days", "3 weeks", "2 months". */
export function ageWords(days: number): string {
  if (days <= 0) return "today";
  if (days === 1) return "1 day";
  if (days < 21) return `${days} days`;
  if (days < 60) return `${Math.floor(days / 7)} weeks`;
  return `${Math.floor(days / 30)} months`;
}

const ISO = /^\d{4}-\d{2}-\d{2}$/;

/** A date, short. A stale one says "old" with its age in words. */
export function Dated({ iso, today, after = 7 }: { iso: string; today: string; after?: number }) {
  const days = ageDays(iso, today);
  return (
    <>
      {dayLabel(iso)}
      {days > after && <b className="wd-old"> · old, {ageWords(days)}</b>}
    </>
  );
}

/** A cell that holds a date or some text: a date gets its age, text gets short dates. */
export function DatedText({ text, today, after = 7 }: { text: string; today: string; after?: number }) {
  if (ISO.test(text)) return <Dated iso={text} today={today} after={after} />;
  return <>{shortDates(text)}</>;
}

/** Every YYYY-MM-DD in engine text as "Dec 3". */
export function shortDates(text: string): string {
  return text.replace(/\b(\d{4})-(\d{2})-(\d{2})\b/g, (whole) => dayLabel(whole));
}

/** The first sentence, and what follows it ("" when there is nothing more). */
export function firstSentence(text: string): [string, string] {
  const m = text.match(/^(.*?[.!?])(\s+[\s\S]*)?$/);
  if (!m) return [text, ""];
  return [m[1], (m[2] ?? "").trim()];
}

/** When the report on screen is a kept one: the time it was read ("14:02"). Null for a fresh read. */
export const KeptAt = createContext<string | null>(null);

/** The line that answers the section, with its mark. `asOf` keeps the date of the numbers. */
export function Answer({
  mark,
  asOf,
  today,
  children,
}: {
  mark: MarkKind;
  asOf?: string;
  today?: string;
  children: ReactNode;
}) {
  const keptAt = useContext(KeptAt);
  return (
    <p className="wd-answer">
      <Mark kind={mark} /> <span className="wd-answer-text">{children}</span>
      {keptAt ? (
        <span className="wd-asof"> · measured at {keptAt}, not now</span>
      ) : (
        asOf &&
        today && (
          <span className="wd-asof">
            {" "}
            · read <Dated iso={asOf} today={today} />
          </span>
        )
      )}
    </p>
  );
}

/** Folded detail. It opens for print, and goes back after, unless the reader had opened it. */
export function Fold({ summary, children }: { summary: ReactNode; children: ReactNode }) {
  const box = useRef<HTMLDetailsElement>(null);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const open = () => {
      if (!el.open) {
        el.open = true;
        el.dataset.wdPrint = "1";
      }
    };
    const close = () => {
      if (el.dataset.wdPrint) {
        el.open = false;
        delete el.dataset.wdPrint;
      }
    };
    window.addEventListener("beforeprint", open);
    window.addEventListener("afterprint", close);
    return () => {
      window.removeEventListener("beforeprint", open);
      window.removeEventListener("afterprint", close);
    };
  }, []);
  return (
    <details className="wd-fold" ref={box}>
      <summary>{summary}</summary>
      {children}
    </details>
  );
}

/** One column of a data table. `text` is what the cell says, to find a column that never changes. */
export interface Col<T> {
  key: string;
  label: string;
  num?: boolean;
  text: (r: T) => string;
  cell?: (r: T) => ReactNode;
  /** Keep the column even when every row says the same. */
  keep?: boolean;
  /** When every row says the same, drop it without a note: the answer line already says it. */
  quiet?: boolean;
}

/** The flag on a row that needs a look: a shape and words for a screen reader. */
function Flag() {
  return (
    <span className="wd-flag">
      <span aria-hidden="true">▲</span>
      <span className="wd-sr">Look at this: </span>
    </span>
  );
}

export interface DataTableProps<T> {
  rows: T[];
  cols: Col<T>[];
  label: string;
  rowKey: (r: T) => string;
  /** True for a row that needs something. Those show first, and never fold. */
  need?: (r: T) => boolean;
  /** Most rows shown before the fold. Rows that need something always show. */
  max?: number;
  /** Keep the row order, so a month list stays a timeline. */
  keepOrder?: boolean;
  /** What the closed fold says, given how many rows it holds and whether it holds them all. */
  more?: (n: number, all: boolean) => string;
  /** When no row needs a look, fold every row: the section's answer already says so. */
  calm?: boolean;
}

/** A table that says what is the same once, flags what needs a look, and folds the fine rows. */
export function DataTable<T>({
  rows,
  cols,
  label,
  rowKey,
  need = () => false,
  max = 5,
  keepOrder = false,
  more = (n, all) => (all ? `Show all ${n}, all fine` : `Show ${n} more, all fine`),
  calm = false,
}: DataTableProps<T>) {
  const same = rows.length > 1 ? cols.filter((c) => !c.keep && rows.every((r) => c.text(r) === c.text(rows[0]))) : [];
  const shown = cols.filter((c) => !same.includes(c));
  const needing = rows.filter(need);
  const room = calm && needing.length === 0 ? 0 : Math.max(0, max - needing.length);
  const fine = rows.filter((r) => !need(r));
  const fineShown = new Set(fine.slice(0, room));
  const visible = (keepOrder ? rows : [...needing, ...fine]).filter((r) => need(r) || fineShown.has(r));
  const folded = rows.filter((r) => !need(r) && !fineShown.has(r));
  const table = (list: T[], name: string) => (
    <div className="wd-table">
      <TableWrap>
        <table aria-label={name}>
          <thead>
            <tr>
              {shown.map((c) => (
                <th key={c.key} scope="col" className={c.num ? "num" : undefined}>
                  {c.label}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {list.map((r) => (
              <tr key={rowKey(r)} className={need(r) ? "row-open wd-need" : undefined}>
                {shown.map((c, i) => (
                  <td key={c.key} className={c.num ? "num" : undefined}>
                    {i === 0 && need(r) && <Flag />}
                    <span className="wd-cell">{c.cell ? c.cell(r) : c.text(r)}</span>
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </TableWrap>
    </div>
  );
  return (
    <>
      {same.some((c) => !c.quiet) && (
        <p className="wd-same muted">
          Same for all:{" "}
          {same
            .filter((c) => !c.quiet)
            .map((c) => `${c.label} ${c.text(rows[0])}`)
            .join(" · ")}
        </p>
      )}
      {visible.length > 0 && table(visible, label)}
      {folded.length > 0 && (
        <Fold summary={more(folded.length, folded.length === rows.length)}>{table(folded, `${label}, the rest`)}</Fold>
      )}
    </>
  );
}
