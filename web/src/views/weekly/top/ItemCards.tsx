import { useEffect, useRef, useState } from "react";
import { friendlyDates } from "../../../format";

/** One item of a check, in the new shape. Until the engine sends it, the old `{name, count, next}` shape stays. */
export interface RichItem {
  title: string;
  accounts: string[];
  months: string[];
  rows: number;
  gap: string | number;
  reasons: string[];
  question?: string;
  href?: string;
}

/** True for an item in the new shape: a title and a list of reasons. */
export function isRich(x: unknown): x is RichItem {
  const o = x as Partial<RichItem> | null;
  return !!o && typeof o.title === "string" && Array.isArray(o.reasons) && Array.isArray(o.accounts);
}

/** The size of a gap as one number, so the largest comes first. "$1,200.50" and 1200.5 both read 1200.5. */
export function gapSize(g: string | number): number {
  if (typeof g === "number") return Math.abs(g);
  const n = Number.parseFloat(g.replace(/[^0-9.-]/g, ""));
  return Number.isNaN(n) ? 0 : Math.abs(n);
}

export function bySize(items: RichItem[]): RichItem[] {
  return [...items].sort((a, b) => gapSize(b.gap) - gapSize(a.gap));
}

/** Clean plain text with line breaks, ready to paste into a chat. */
export function itemText(i: RichItem): string {
  const lines = [i.title];
  if (i.accounts.length) lines.push(`Accounts: ${i.accounts.join(", ")}`);
  if (i.months.length) lines.push(`Months: ${i.months.join(", ")}`);
  lines.push(`Rows: ${i.rows}`, `Gap: ${i.gap}`);
  if (i.reasons.length) lines.push("Reasons:", ...i.reasons.map((r) => `- ${r}`));
  if (i.question) lines.push(`Question: ${i.question}`);
  return lines.join("\n");
}

export function allText(heading: string, items: RichItem[]): string {
  return [`${heading}: ${items.length} ${items.length === 1 ? "item" : "items"}`, ...bySize(items).map(itemText)].join(
    "\n\n",
  );
}

/** A button that copies text. It says "Copied" for 2 seconds, or says plainly that copying failed. */
export function CopyButton({ text, label, what }: { text: string; label: string; what: string }) {
  const [state, setState] = useState<"idle" | "done" | "failed">("idle");
  const timer = useRef<ReturnType<typeof setTimeout>>();
  useEffect(() => () => clearTimeout(timer.current), []);
  const copy = async () => {
    try {
      if (!navigator.clipboard?.writeText) throw new Error("no clipboard");
      await navigator.clipboard.writeText(text);
      setState("done");
    } catch {
      setState("failed");
    }
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setState("idle"), state === "failed" ? 6000 : 2000);
  };
  return (
    <span className="wt-copy">
      <button type="button" className="wt-btn wt-btn-quiet" onClick={copy} aria-label={`${label} ${what}`}>
        {label}
      </button>
      <output className={`wt-copy-note${state === "failed" ? " wt-copy-failed" : ""}`}>
        {state === "done" && "Copied"}
        {state === "failed" && "Copy failed. Select the text and copy it yourself."}
      </output>
    </span>
  );
}

/** One small card per item, the largest gap first, each with Copy and one button to decide it. */
export function ItemCards({ heading, items }: { heading: string; items: RichItem[] }) {
  const sorted = bySize(items);
  return (
    <div className="wt-items">
      <div className="wt-items-tools">
        <span className="muted">
          {items.length} {items.length === 1 ? "item" : "items"}, largest gap first
        </span>
        <CopyButton text={allText(heading, items)} label="Copy all" what={heading} />
      </div>
      <ul className="wt-item-list">
        {sorted.map((i) => (
          <li key={`${i.title}-${i.accounts.join("|")}-${i.months.join("|")}`} className="wt-item">
            <h5 className="wt-item-title">{friendlyDates(i.title)}</h5>
            <dl className="wt-item-facts">
              {i.accounts.length > 0 && (
                <div>
                  <dt>Accounts</dt>
                  <dd>{i.accounts.join(" and ")}</dd>
                </div>
              )}
              {i.months.length > 0 && (
                <div>
                  <dt>Months</dt>
                  <dd>{i.months.join(", ")}</dd>
                </div>
              )}
              <div>
                <dt>Rows</dt>
                <dd>{i.rows}</dd>
              </div>
              <div>
                <dt>Gap</dt>
                <dd>
                  <b>{i.gap}</b>
                </dd>
              </div>
            </dl>
            {i.reasons.length > 0 && (
              <ul className="wt-item-reasons">
                {i.reasons.map((r) => (
                  <li key={r}>{friendlyDates(r)}</li>
                ))}
              </ul>
            )}
            <div className="wt-item-foot">
              {i.href && (
                <a className="wt-btn" href={i.href}>
                  Decide this one
                  <span className="wt-sr">: {i.title}</span>
                </a>
              )}
              <CopyButton text={itemText(i)} label="Copy" what={i.title} />
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}
