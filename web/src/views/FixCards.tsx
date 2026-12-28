import { type KeyboardEvent, type ReactNode, useLayoutEffect, useMemo, useRef, useState } from "react";
import { dateLabel } from "../format";
import type { FixChoice, FixConfidence, FixRow } from "../types";
import { type CategoryChoice, type CategoryKind, CategoryPicker } from "./CategoryPicker";
import "./corrections.css";

export const CONFIDENCE: Record<FixConfidence, string> = { sure: "Sure", likely: "Likely", "not-sure": "Not sure" };
const RANK: Record<FixConfidence, number> = { sure: 0, likely: 1, "not-sure": 2 };
const ROLE = { this: "This row", other: "Possible other side", partner: "What it is linked to" };

export function reviewPayee(row: FixRow) {
  return [row.merchant, row.text, row.bank_text]
    .find(
      (s) =>
        s?.trim() &&
        !/^(?:card purchase|purchase|payment|withdrawal|deposit|paypal|paypal payment|payment to paypal)$/i.test(
          s.trim(),
        ),
    )
    ?.trim();
}

/** Number matching rows once per loaded list. Sorting and filtering keep the same labels. */
export function matchingEntries(rows: FixRow[]) {
  const groups = new Map<string, number[]>();
  for (const row of rows) {
    const payee = (reviewPayee(row) ?? row.text).trim().toLowerCase();
    const key = JSON.stringify([row.account, row.day, row.cents, row.currency || "CAD", payee]);
    const group = groups.get(key);
    if (group) group.push(row.pk);
    else groups.set(key, [row.pk]);
  }
  const labels = new Map<number, string>();
  for (const group of groups.values()) {
    if (group.length < 2) continue;
    group.sort((a, b) => a - b);
    group.forEach((pk, i) => labels.set(pk, `Matching entry ${i + 1} of ${group.length}`));
  }
  return labels;
}

export function PayeeEvidence({ row, match }: { row: FixRow; match?: string }) {
  const name = reviewPayee(row);
  return (
    <div className="fix-payee">
      {match && (
        <div>
          <strong>{match}</strong> · Separate MoneyWiz rows with the same date, account, amount and{" "}
          {name ? "payee" : "description"}.
        </div>
      )}
      {name ? (
        <>
          <span>
            {row.merchant?.trim() === name ? "Merchant" : row.text?.trim() === name ? "MoneyWiz" : "Description"}
          </span>{" "}
          <strong>{name}</strong>
        </>
      ) : (
        <strong>Merchant unavailable. Check the original transaction before deciding.</strong>
      )}
      {row.processor_hint && <div className="correction-risk">Unconfirmed PayPal match, {row.processor_hint}</div>}
    </div>
  );
}

/** The money trail: this row, each possible other side, and what that side is linked to. */
export function moneyTrail(r: FixRow) {
  const line = (
    role: keyof typeof ROLE,
    x: { day: string; account: string; text: string; cents: number; currency: string; linked?: string | null },
  ) => ({ role, day: x.day, account: x.account, text: x.text, cents: x.cents, currency: x.currency, linked: x.linked });
  const partners = r.story?.card?.partners ?? [];
  return [
    line("this", r),
    ...(r.story?.others ?? []).flatMap((o) => [
      line("other", o),
      ...partners.filter((p) => p.linked === o.account && p.cents === -o.cents).map((p) => line("partner", p)),
    ]),
  ];
}

/** Easiest first: sure, then likely, then not sure; newest first inside each. */
export function easiestCards(rows: FixRow[]): FixRow[] {
  const rank = (r: FixRow) => RANK[r.story?.card?.confidence ?? "not-sure"];
  return [...rows].sort((a, b) => rank(a) - rank(b) || (a.day < b.day ? 1 : a.day > b.day ? -1 : a.pk - b.pk));
}

const signed = (cents: number, currency: string) =>
  `${cents > 0 ? "+" : ""}${(cents / 100).toLocaleString("en-CA", { style: "currency", currency: currency || "CAD" })}`;
const weekday = (iso: string) => new Date(`${iso}T12:00:00`).toLocaleDateString("en-CA", { weekday: "long" });
const path = (category: string) => category.replace(/\//g, " > ");

interface Option {
  id: string;
  label: string;
  effect: string;
  primary?: boolean;
  /** Removes a row or moves a link. */
  removes?: boolean;
  run: () => void;
}

export interface FixCardsProps {
  /** The rows of one group. */
  rows: FixRow[];
  entries: Map<number, string>;
  groupTitle: string;
  /** Plain words for the pick a row has, or "" when it has none. */
  picked: (r: FixRow) => string;
  refused: Record<string, string>;
  catKinds: Record<string, string>;
  matches: (query: string, row: FixRow) => string[];
  onChoice: (r: FixRow, c: FixChoice) => void;
  catalog: CategoryChoice[];
  onCreate: (r: FixRow, path: string, kind: CategoryKind) => void;
  transferPicker: (r: FixRow, cancel: () => void, advance: (gid?: string) => void) => ReactNode;
  onCategory: (r: FixRow, category: string) => void;
  onUndo: (r: FixRow) => void;
  /** Apply is writing: keys pick nothing. */
  locked?: boolean;
}

/** One row at a time: everything about it, one recommendation and the options. */
export function FixCards(props: FixCardsProps) {
  const { rows, picked, entries } = props;
  const order = useMemo(() => easiestCards(rows), [rows]);
  /** The row on screen; "end" is the summary; null is the first row with no pick. */
  const [cursor, setCursor] = useState<number | "end" | null>(
    () => order.find((row) => props.refused[String(row.pk)] && !picked(row))?.pk ?? null,
  );
  const [last, setLast] = useState<number | null>(null);
  const [transferring, setTransferring] = useState<number | null>(null);
  const [picking, setPicking] = useState<number | null>(null);
  const box = useRef<HTMLFieldSetElement>(null);

  const open = order.find((r) => !picked(r));
  const current = cursor === "end" ? undefined : (order.find((r) => r.pk === cursor) ?? open);
  const at = current ? order.indexOf(current) : order.length;
  const focus = () =>
    setTimeout(() => {
      box.current?.focus({ preventScroll: true });
      box.current?.scrollIntoView?.({ block: "start" });
    }, 0);
  const show = (next: number | "end") => {
    setCursor(next);
    setTransferring(null);
    setPicking(null);
    focus();
  };
  /** The next row with no pick after this one, then from the start; the summary when none is left. */
  const advance = (from: FixRow, alsoDone?: string) => {
    const i = order.indexOf(from);
    const next = [...order.slice(i + 1), ...order.slice(0, i)].find((r) => !picked(r) && r.gid !== alsoDone);
    setLast(from.pk);
    show(next ? next.pk : "end");
  };
  const skip = () => show(order[at + 1]?.pk ?? "end");
  const back = () => {
    const previous = order[Math.max(0, at - 1)];
    if (previous) show(previous.pk);
  };
  const undo = (r: FixRow) => {
    props.onUndo(r);
    setLast(null);
    show(r.pk);
  };
  const lastRow = order.find((r) => r.pk === last && picked(r));

  const card = current?.story?.card;
  const history = current?.story?.before_counts ?? [];
  const suggested = card?.choices[0]?.category;
  const conflicting = !!suggested && history.some((c) => c.category !== suggested);
  const priorCategories = history.map((c) => `${path(c.category)} (${c.count})`).join(", ");
  const options: Option[] = [];
  if (current && card && !picked(current)) {
    for (const [i, c] of card.choices.entries()) {
      options.push({
        id: `${c.action}|${c.category ?? c.other_gid ?? ""}`,
        label: c.label,
        effect: c.effect,
        primary: i === 0,
        removes: c.action === "delete" || c.action === "relink",
        // "Decide later" is no pick: the card only moves on.
        run:
          c.action === "later"
            ? skip
            : () => {
                props.onChoice(current, c);
                // A link settles the other row too; a delete keeps it, so it still asks.
                advance(current, c.action === "delete" ? undefined : c.other_gid);
              },
      });
    }
    options.push({
      id: "picker",
      label: "Another category…",
      effect: "Choose from all your categories.",
      run: () => setPicking(current.pk),
    });
    options.push({
      id: "other-transfer",
      label: "Transfer options",
      effect: "Find the matching row or record a gift or outside investment.",
      run: () => setTransferring(current.pk),
    });
    if (!card.choices.some((c) => c.action === "later")) {
      options.push({
        id: "later",
        label: "Decide later",
        effect: "Nothing changes. It asks again next time.",
        run: skip,
      });
    }
  }

  /** When the card on screen showed: Enter alone removes nothing right after. */
  const shownAt = useRef(0);
  const currentPk = current?.pk;
  useLayoutEffect(() => {
    if (currentPk !== undefined) shownAt.current = Date.now();
  }, [currentPk]);
  /** Runs before the focused button or field: a held key, or a too-early Enter, never reaches it. */
  const guardKey = (e: KeyboardEvent<HTMLFieldSetElement>) => {
    const t = e.target as HTMLElement;
    if (t.closest("summary")) return;
    const picks = e.key === "Enter" || e.key === " " || /^[1-9]$/.test(e.key);
    const early =
      e.key === "Enter" &&
      Date.now() - shownAt.current < 400 &&
      (t.closest("button") ? t.closest("[data-removes]") !== null : options[0]?.removes === true);
    if (props.locked || (e.repeat && picks) || early) {
      e.preventDefault();
      e.stopPropagation();
    }
  };

  const onKey = (e: KeyboardEvent<HTMLFieldSetElement>) => {
    const t = e.target as HTMLElement;
    if (
      transferring !== null ||
      picking !== null ||
      t.closest("input, select, textarea, summary") ||
      e.metaKey ||
      e.ctrlKey ||
      e.altKey
    )
      return;
    const k = e.key;
    const n = Number(k);
    if (n >= 1 && n <= 9 && options[n - 1]) options[n - 1].run();
    // Enter on a focused button presses that button.
    else if (k === "Enter" && !t.closest("button") && options[0]) options[0].run();
    else if (k === "s" || k === "ArrowRight") current && skip();
    else if (k === "b" || k === "ArrowLeft") back();
    else if (k === "u" && lastRow) undo(lastRow);
    else if (k === "c" && current && !picked(current)) setPicking(current.pk);
    else return;
    e.preventDefault();
  };

  const done = order.filter((r) => picked(r)).length;
  return (
    <fieldset
      className="fixcard-box"
      aria-label="Decide one row"
      // biome-ignore lint/a11y/noNoninteractiveTabindex: one keyboard region for the card shortcuts (WCAG 2.1.1)
      tabIndex={0}
      ref={box}
      onKeyDownCapture={guardKey}
      onKeyDown={onKey}
    >
      <div className="fixcard-progress">
        <output aria-label="card position">
          {current ? `${at + 1} of ${order.length}` : `${done} of ${order.length} decided`}{" "}
          <span className="muted">{props.groupTitle}</span>
        </output>
        <button type="button" className="fix-btn" onClick={back} disabled={at === 0}>
          Back
        </button>
        <button type="button" className="fix-btn" onClick={skip} disabled={!current}>
          Skip
        </button>
        <progress aria-label="group progress" max={order.length} value={current ? at + 1 : done} />
      </div>
      {lastRow && current && (
        <div className="fixcard-undo">
          <output aria-label="last pick">
            {entries.has(lastRow.pk) && `${entries.get(lastRow.pk)} · `}
            {lastRow.story?.card?.title}: {picked(lastRow)}.
          </output>
          <button type="button" className="fix-btn" onClick={() => undo(lastRow)}>
            Undo
          </button>
        </div>
      )}
      {!current && (
        <div className="panel fixcard" aria-label="summary">
          <h3 className="fixcard-title">
            {done === order.length ? "You decided every row here" : `${order.length - done} left for later`}
          </h3>
          <ul className="fixcard-summary">
            {order
              .filter((r) => picked(r))
              .map((r) => (
                <li key={r.pk}>
                  <span>
                    {entries.has(r.pk) && `${entries.get(r.pk)} · `}
                    {reviewPayee(r) || r.text}, {r.story?.card?.title}, {dateLabel(r.day)}. <strong>{picked(r)}</strong>
                  </span>
                  <button
                    type="button"
                    className="fix-btn"
                    aria-label={`Undo: ${entries.get(r.pk) ?? (reviewPayee(r) || r.text)}`}
                    onClick={() => undo(r)}
                  >
                    Undo
                  </button>
                </li>
              ))}
          </ul>
          {done > 0 && <p>Review your choices before applying them to MoneyWiz.</p>}
          <div className="cat-buttons">
            {done < order.length && open && (
              <button type="button" className="fix-btn" onClick={() => show(open.pk)}>
                Show the rows left
              </button>
            )}
          </div>
        </div>
      )}

      {current && card && (
        <article className="panel fixcard">
          <h3 className="fixcard-title">{card.title}</h3>
          <PayeeEvidence row={current} match={entries.get(current.pk)} />
          <p className="fixcard-meta">
            {weekday(current.day)}, {dateLabel(current.day)}.{" "}
            {current.category ? `Current category is ${path(current.category)}.` : "No category yet."} {card.added_by}
          </p>
          {current.memo && !current.memo.startsWith("Added by cashcast") && (
            <p className="fixcard-bank">Memo: {current.memo}</p>
          )}
          {(card.text_words || current.bank_text || current.text !== reviewPayee(current)) && (
            <p className="fixcard-bank">
              {card.text_words && <strong>{card.text_words}. </strong>}
              {current.bank_text && `Bank's text: ${current.bank_text}`}
              {current.text !== current.bank_text &&
                current.text !== reviewPayee(current) &&
                ` MoneyWiz: ${current.text || "none"}`}
            </p>
          )}
          {props.refused[String(current.pk)] && (
            <p role="alert" className="fix-refused">
              {props.refused[String(current.pk)]}
            </p>
          )}

          <section aria-label="My recommendation" className="fixcard-advice">
            <h4>
              Suggested choice{" "}
              <span className={`chip ${card.confidence === "sure" ? "cat-ok" : "cat-warn"}`}>
                {CONFIDENCE[card.confidence]}
              </span>
            </h4>
            {!card.sentence.includes(card.recommendation) && <strong>{card.recommendation}</strong>}
            <p>{card.sentence}</p>
            {card.reason !== card.sentence && <p>{card.reason}</p>}
            {conflicting && (
              <p className="correction-risk">Previous categories for this payee include {priorCategories}.</p>
            )}
          </section>

          {picked(current) ? (
            <div className="fixcard-done">
              <span className="chip cat-ok">{picked(current)}</span>
              <button type="button" className="fix-btn" onClick={() => undo(current)}>
                Change my pick
              </button>
            </div>
          ) : transferring === current.pk ? (
            props.transferPicker(
              current,
              () => {
                setTransferring(null);
                focus();
              },
              (gid) => advance(current, gid),
            )
          ) : picking === current.pk ? (
            <CategoryPicker
              current={current.category}
              catalog={props.catalog}
              onCreate={(path, kind) => {
                props.onCreate(current, path, kind);
                advance(current);
              }}
              cents={current.cents}
              currency={current.currency}
              catKinds={props.catKinds}
              matches={(q) => props.matches(q, current)}
              onPick={(c) => {
                props.onCategory(current, c);
                advance(current);
              }}
              onCancel={() => {
                setPicking(null);
                focus();
              }}
            />
          ) : (
            <ol className="fixcard-options" aria-label="Options">
              {options.map((o, i) => (
                <li key={o.id}>
                  <button
                    type="button"
                    className={`fix-btn${o.primary ? " primary" : ""}`}
                    data-removes={o.removes || undefined}
                    onClick={o.run}
                  >
                    <kbd>{i + 1}</kbd>
                    <span>
                      <span className="fixcard-label">{o.label}</span>
                      <span className="fixcard-effect">{o.effect}</span>
                    </span>
                  </button>
                </li>
              ))}
            </ol>
          )}
          <details
            className="correction-evidence print-detail"
            key={current.pk}
            open={card.choices.some((c) => c.action === "delete" || c.action === "relink") || !!card.partners?.length}
          >
            <summary>Transaction details and history</summary>
            <section aria-label="Money trail">
              <h4>Money trail</h4>
              <ol className="fixcard-trail">
                {moneyTrail(current).map((t, i) => (
                  // Two identical rows are possible, so the position is part of the key.
                  <li key={`${i}|${t.role}|${t.day}|${t.account}`} data-role={t.role}>
                    <span className="fixcard-role">{ROLE[t.role]}</span>
                    <span>
                      {dateLabel(t.day)}, {t.account}
                      {t.role !== "this" && t.text && `, ${t.text}`}
                      {t.linked && `, already a transfer with ${t.linked}`}
                    </span>
                    <strong className="fixcard-amount">{signed(t.cents, t.currency)}</strong>
                  </li>
                ))}
              </ol>
            </section>

            {(current.story?.usual?.biggest.length ?? 0) > 0 && (
              <section aria-label="Biggest rows">
                <h4>Biggest rows in that period</h4>
                <ul className="fixcard-list">
                  {current.story?.usual?.biggest.map((b) => (
                    <li key={`${b.day}|${b.account}|${b.cents}|${b.text}`}>
                      {dateLabel(b.day)}, {b.account}, {signed(b.cents, b.currency)}, {b.text}
                    </li>
                  ))}
                </ul>
              </section>
            )}

            {((current.story?.before.length ?? 0) > 0 || (!conflicting && history.length > 0)) && (
              <section aria-label="This payee before">
                <h4>This payee before</h4>
                {!conflicting && <p>{priorCategories}</p>}
                <ul className="fixcard-list">
                  {current.story?.before.map((b, i) => (
                    // Two identical rows are possible, so the position is part of the key.
                    <li key={`${i}|${b.day}|${b.cents}`}>
                      {dateLabel(b.day)}, {signed(b.cents, b.currency)}, {path(b.category)}
                    </li>
                  ))}
                </ul>
              </section>
            )}
          </details>
          <p className="fixcard-keys">
            <kbd>1 to 9</kbd> choose. <kbd>Enter</kbd> accepts the suggestion. <kbd>C</kbd> opens categories.{" "}
            <kbd>S</kbd> skips. <kbd>B</kbd> goes back. <kbd>U</kbd> undoes.
          </p>
        </article>
      )}
    </fieldset>
  );
}
