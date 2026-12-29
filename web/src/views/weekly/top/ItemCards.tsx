import { useEffect, useRef, useState } from "react";
import { friendlyDates, monthLabel } from "../../../format";

/** One open item of a check, in the statistics lane's shape (`SyncCheckItem` in types.ts on that lane). Until it is on main, the same field names. */
export interface RichItem {
  kind: string;
  title: string;
  months: string[];
  rows: number;
  /** The gap as text without a currency sign, or null. */
  gap: string | number | null;
  reasons: string[];
  /** What the owner has to answer, one sentence. */
  ask: string;
  /** The page that settles it, or null. */
  link: string | null;
  accounts?: string[];
}

/** True for an item in the new shape. The old `{name, count, next}` shape is not. */
export function isRich(x: unknown): x is RichItem {
  const o = x as Partial<RichItem> | null;
  return (
    !!o &&
    typeof o.title === "string" &&
    typeof o.ask === "string" &&
    typeof o.rows === "number" &&
    Array.isArray(o.reasons) &&
    Array.isArray(o.months)
  );
}

/** The size of a gap as one number, so the largest comes first. "$1,200.50", "1200.50" and 1200.5 all read 1200.5; no gap reads 0. */
export function gapSize(g: string | number | null): number {
  if (g === null) return 0;
  if (typeof g === "number") return Math.abs(g);
  const n = Number.parseFloat(g.replace(/[^0-9.-]/g, ""));
  return Number.isNaN(n) ? 0 : Math.abs(n);
}

const monthText = (m: string) => (/^\d{4}-\d{2}$/.test(m) ? monthLabel(m) : m);
const gapText = (g: string | number | null) =>
  g === null ? null : typeof g === "number" ? `$${g}` : g.startsWith("$") ? g : `$${g}`;

export function bySize(items: RichItem[]): RichItem[] {
  return [...items].sort((a, b) => gapSize(b.gap) - gapSize(a.gap));
}

/** Clean plain text with line breaks, ready to paste into a chat. */
export function itemText(i: RichItem): string {
  const lines = [i.title];
  if (i.accounts?.length) lines.push(`Accounts: ${i.accounts.join(", ")}`);
  if (i.months.length) lines.push(`Months: ${i.months.map(monthText).join(", ")}`);
  lines.push(`Rows: ${i.rows}`);
  if (i.gap !== null) lines.push(`Gap: ${gapText(i.gap)}`);
  if (i.reasons.length) lines.push("Reasons:", ...i.reasons.map((r) => `- ${r}`));
  if (i.ask) lines.push(`Question: ${i.ask}`);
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
          {items.length} {items.length === 1 ? "item" : "items"}
          {items.some((i) => i.gap !== null) ? ", largest gap first" : ""}
        </span>
        <CopyButton text={allText(heading, items)} label="Copy all" what={heading} />
      </div>
      <ul className="wt-item-list">
        {sorted.map((i) => (
          <li key={`${i.kind}-${i.title}-${i.months.join("|")}`} className="wt-item">
            <h5 className="wt-item-title">{friendlyDates(i.title)}</h5>
            <dl className="wt-item-facts">
              {i.accounts && i.accounts.length > 0 && (
                <div>
                  <dt>Accounts</dt>
                  <dd>{i.accounts.join(" and ")}</dd>
                </div>
              )}
              {i.months.length > 0 && (
                <div>
                  <dt>Months</dt>
                  <dd>{i.months.map(monthText).join(", ")}</dd>
                </div>
              )}
              <div>
                <dt>Rows</dt>
                <dd>{i.rows}</dd>
              </div>
              {i.gap !== null && (
                <div>
                  <dt>Gap</dt>
                  <dd>
                    <b>{gapText(i.gap)}</b>
                  </dd>
                </div>
              )}
            </dl>
            {i.reasons.length > 0 && (
              <ul className="wt-item-reasons">
                {i.reasons.map((r) => (
                  <li key={r}>{friendlyDates(r)}</li>
                ))}
              </ul>
            )}
            {i.ask && (
              <p className="wt-item-ask">
                <b>Question:</b> {friendlyDates(i.ask)}
              </p>
            )}
            <div className="wt-item-foot">
              {i.link && (
                <a className="wt-btn" href={i.link}>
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
