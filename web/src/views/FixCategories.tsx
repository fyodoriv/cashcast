import { type KeyboardEvent, type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { LoadLine, useRead } from "../LoadStatus";
import { TableWrap } from "../TableWrap";
import { fetchCategories, fetchFixRows, fetchOpenTransfers, runAction, stageFixes } from "../api";
import { dateLabel } from "../format";
import type {
  ActionResult,
  FixChoice,
  FixDecidedAccount,
  FixEdit,
  FixMatch,
  FixRow,
  FixRows,
  FixSettled,
  FixStageRequest,
  FixStageResult,
  MoneyWizCategories,
  OpenTransfers,
  TransferLine,
  TransferPair,
} from "../types";
import { type CategoryKind, CategoryPicker, categoryKey } from "./CategoryPicker";
import { FixCards, PayeeEvidence, matchingEntries, reviewPayee } from "./FixCards";
import { forgetPicks, markStaged, restorePicks, savePicks, takeStaged } from "./fixPicks";

export interface FixCategoriesApi {
  load: (user: string, signal?: AbortSignal) => Promise<FixRows>;
  categories: (user: string, signal?: AbortSignal) => Promise<MoneyWizCategories>;
  transfers: (user: string, signal?: AbortSignal) => Promise<OpenTransfers>;
  stage: (user: string, req: FixStageRequest) => Promise<FixStageResult>;
  run: (
    user: string,
    name: string,
    values: Record<string, string | boolean>,
    confirm: boolean,
  ) => Promise<ActionResult>;
}

const realApi: FixCategoriesApi = {
  load: fetchFixRows,
  categories: fetchCategories,
  transfers: fetchOpenTransfers,
  stage: stageFixes,
  run: runAction,
};

/**
 * One pick per row. "set" and "transfer" change MoneyWiz when the batch is applied (a transfer joins
 * the row with its equal and opposite row); "leave" only stops the question: the row counts as before.
 * `partner` marks the second row of a pair: the pair makes one edit, from the first row.
 */
export type Decision =
  | { kind: "set"; category: string; categoryKind?: CategoryKind; create?: boolean }
  | { kind: "leave"; reason: string }
  | { kind: "delete"; copy_of: string }
  | {
      kind: "transfer";
      account: string;
      other_gid?: string;
      /** A moved link: the row in the wrong account. `account` then names where the money left. */
      false_gid?: string;
      pair?: number;
      partner?: boolean;
      /** The pick this link replaced on the partner row: undo gives it back. */
      was?: Decision;
    };

/** Short tab names, and the order that settles the most rows per minute comes from `ease`. */
export const SHORT: Record<string, string> = {
  "wrong-kind": "Wrong kind",
  uncategorized: "No category",
  "refund-in-income": "Refunds",
  "own-move-candidate": "Moves between accounts",
  "outlier-month": "Unusually big months",
  "outlier-row": "One huge row",
  "off-net-worth": "Accounts left out",
};

/** Groups with the most one-click answers (suggestions) come first; the rest keep the engine's order. */
export function easiest<T extends { word: string }>(groups: T[], rows: FixRow[]): T[] {
  const ready = (w: string) => rows.filter((r) => r.group === w && r.suggested).length;
  return groups
    .map((g, i) => ({ g, i, n: ready(g.word) }))
    .sort((a, b) => b.n - a.n || a.i - b.i)
    .map((x) => x.g);
}

/** The group tab for open transfer pairs; it has no rows of its own. */
export const TRANSFERS = "transfers-to-check";

const BACKUP = /Backup of the database before the change: (.+)/;
const VERIFIED = /^Verified (\d+) of (\d+) (?:changes?|edits?)\b[^\n]*/m;

/** "2 rows → A/B": what a batch of picks changes, by category, biggest first. */
export function summarize(picks: Pick<FixEdit, "category" | "delete" | "relink_from" | "transfer_with">[]): string[] {
  const counts = new Map<string, number>();
  for (const p of picks) {
    const label =
      p.category ||
      (p.delete
        ? "Remove duplicate"
        : p.relink_from
          ? `Correct link with ${p.relink_from}`
          : `Link with ${p.transfer_with}`);
    counts.set(label, (counts.get(label) ?? 0) + 1);
  }
  return [...counts.entries()]
    .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
    .map(([category, n]) => `${n} ${n === 1 ? "row" : "rows"} → ${category}`);
}

const payee = (r: FixRow) => reviewPayee(r)?.toLowerCase();
const key = (r: FixRow) => String(r.pk);
const money = (cents: number, currency: string) =>
  (cents / 100).toLocaleString("en-CA", { style: "currency", currency: currency || "CAD" });
const amount = (r: FixRow) => money(r.cents, r.currency);

/** Rows drawn at first, and added by each "Show more": a 2,000-row group paints at once. */
export const PAGE = 50;

/** "2023–2026", or "2025" for one year, from year numbers as text. */
export function yearSpan(years: string[]): string {
  if (years.length === 0) return "";
  const sorted = [...years].sort();
  const [first, last] = [sorted[0], sorted[sorted.length - 1]];
  return first === last ? first : `${first}–${last}`;
}

/** One line for the matched row: its full date, account, payee and amount. */
const matchLine = (m: FixMatch) =>
  `${dateLabel(m.day)}, ${m.account}, ${m.text}, ${money(m.cents, m.currency)} ${m.currency}`;

/** The shortcut decides both rows. Each must name the other as a proven move. */
export function pairMoves(rows: FixRow[]): [FixRow, FixRow][] {
  const out: [FixRow, FixRow][] = [];
  const used = new Set<number>();
  const days = (r: FixRow) => Date.parse(`${r.day}T00:00:00Z`) / 86400000;
  const byGid = new Map(rows.map((r) => [r.gid, r]));
  for (const a of rows) {
    if (used.has(a.pk) || a.cents >= 0 || !a.gid || a.suggested !== "transfer") continue;
    const gid = moveMate(a)?.gid;
    const b = gid && byGid.get(gid);
    if (!b || used.has(b.pk) || b.suggested !== "transfer" || moveMate(b)?.gid !== a.gid) continue;
    if (a.currency !== b.currency || b.cents !== -a.cents || a.account === b.account) continue;
    if (!(Math.abs(days(b) - days(a)) <= 4)) continue;
    used.add(a.pk);
    used.add(b.pk);
    out.push([a, b]);
  }
  return out;
}

/** The rows of one category and month, for "this is real". */
export function monthBuckets(rows: FixRow[]): { label: string; rows: FixRow[] }[] {
  const by = new Map<string, FixRow[]>();
  for (const r of rows) {
    const k = `${r.day.slice(0, 7)} ${r.category || "no category"}`;
    const list = by.get(k);
    if (list) list.push(r);
    else by.set(k, [r]);
  }
  return [...by.entries()].map(([label, list]) => ({ label, rows: list }));
}

function Btn(props: {
  children: ReactNode;
  onClick: () => void;
  busy?: boolean;
  disabled?: boolean;
  primary?: boolean;
  label?: string;
  pressed?: boolean;
}) {
  return (
    <button
      type="button"
      className={`fix-btn${props.primary ? " primary" : ""}`}
      onClick={props.onClick}
      disabled={props.disabled || props.busy}
      aria-busy={props.busy || undefined}
      aria-label={props.label}
      aria-pressed={props.pressed}
    >
      {props.busy && <span className="fix-spin" aria-hidden="true" />}
      {props.children}
    </button>
  );
}

/** What the page knows about the pair list: it is being read, failed, or ready. */
export type TransferState =
  | { status: "loading" }
  | { status: "error"; message: string }
  | { status: "ready"; pairs: TransferPair[] };

/** Only compare a transaction with its own recorded link. An account group can span unrelated transfers. */
function TransferEvidence({ line }: { line: TransferLine }) {
  const { linked, currency, trace } = line;
  if (!linked) {
    return (
      <>
        {!line.join && !line.candidates && <div>No verified match for this transaction.</div>}
        {trace && <div className="muted fix-detail">{trace}</div>}
      </>
    );
  }
  const differentCurrency = linked.currency && currency && linked.currency !== currency;
  return (
    <div className="transfer-evidence">
      {linked.cents === null ? (
        <strong>The linked amount is unavailable.</strong>
      ) : differentCurrency ? (
        <strong>These entries use different currencies.</strong>
      ) : linked.cents !== -line.cents ? (
        <strong className="transfer-warning">This MoneyWiz link may be wrong. The amounts do not balance.</strong>
      ) : null}
      <div>
        MoneyWiz links this to {linked.account}
        {linked.day && `, ${dateLabel(linked.day)}`}
        {linked.cents !== null && `, ${money(linked.cents, linked.currency || currency)}`}
        {linked.text && `, ${linked.text}`}
      </div>
      {trace && <div className="muted fix-detail">{trace}</div>}
    </div>
  );
}

/** One query value of the page link (`#/fixcategories?name=value`), or "". */
function hashParam(name: string): string {
  const query = window.location.hash.split("?")[1] ?? "";
  return new URLSearchParams(query).get(name) ?? "";
}

/** The rows a link may name: plain rows the writer can join, not already a transfer. */
const linkables = (r: FixRow) => (r.story?.others ?? []).filter((o) => o.linkable && !o.linked && o.gid);

/**
 * One confirm step for every change that is hard to see: a title, what happens, an optional tick box,
 * and one button that shows a loading state. The same part asks before an apply, a forget and a removal.
 */
export function ConfirmDialog({
  label,
  children,
  confirmLabel,
  tick,
  busy = false,
  onConfirm,
  onCancel,
  cancelLabel = "Cancel",
}: {
  label: string;
  children: ReactNode;
  confirmLabel: string;
  /** When set, the confirm button stays off until this box is ticked. */
  tick?: { text: string; checked: boolean; onChange: (on: boolean) => void };
  busy?: boolean;
  onConfirm: () => void;
  onCancel?: () => void;
  cancelLabel?: string;
}) {
  return (
    <fieldset className="cat-confirm" aria-label={label}>
      {children}
      {tick && (
        <label className="cat-check">
          <input type="checkbox" checked={tick.checked} onChange={(e) => tick.onChange(e.target.checked)} /> {tick.text}
        </label>
      )}
      <div className="cat-buttons">
        <Btn primary onClick={onConfirm} disabled={tick ? !tick.checked : false} busy={busy}>
          {confirmLabel}
        </Btn>
        {onCancel && (
          <Btn onClick={onCancel} disabled={busy}>
            {cancelLabel}
          </Btn>
        )}
      </div>
    </fieldset>
  );
}

/** How many decisions the list shows at first, and per "Show more". */
const DECISIONS_PAGE = 20;

type Decision1 =
  | { kind: "row"; key: string; decided: string; row: FixSettled }
  | { kind: "account"; key: string; decided: string; account: FixDecidedAccount };

/**
 * Everything the owner decided earlier, rows and accounts: closed at first, newest first, a page at a time,
 * one search box. Forget asks first, then the row or account asks again.
 */
function YourDecisions({
  rows,
  accounts,
  missing,
  onForget,
}: {
  rows: FixSettled[];
  accounts: FixDecidedAccount[];
  missing: number;
  onForget: (req: Pick<FixStageRequest, "reopen" | "reopen_accounts">) => Promise<void>;
}) {
  const [query, setQuery] = useState("");
  const [shown, setShown] = useState(DECISIONS_PAGE);
  const [asking, setAsking] = useState<Decision1 | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const all = useMemo<Decision1[]>(() => {
    const list: Decision1[] = [
      ...accounts.map((a) => ({ kind: "account" as const, key: `a:${a.account}`, decided: a.decided, account: a })),
      ...rows.map((r) => ({ kind: "row" as const, key: `r:${r.gid}`, decided: r.decided, row: r })),
    ];
    return list.sort((x, y) => (y.decided || "").localeCompare(x.decided || ""));
  }, [rows, accounts]);
  const q = query.trim().toLowerCase();
  const text = (d: Decision1) =>
    d.kind === "row"
      ? `${d.row.text} ${d.row.account} ${d.row.reason}`
      : `${d.account.account} ${d.account.how} ${d.account.reason}`;
  const found = q ? all.filter((d) => text(d).toLowerCase().includes(q)) : all;
  if (all.length === 0 && missing === 0) return null;
  const forget = async (d: Decision1) => {
    setBusy(true);
    setError("");
    try {
      await onForget(d.kind === "row" ? { reopen: [d.row.gid] } : { reopen_accounts: [d.account.account] });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setAsking(null);
      setBusy(false);
    }
  };
  return (
    <fieldset className="panel cat-panel" aria-label="Your decisions">
      <details>
        <summary>Your decisions ({all.length})</summary>
        <p className="muted">
          You answered these earlier, so they do not ask again. Forget one and it comes back to this page.
        </p>
        {missing > 0 && (
          <p className="muted">
            {missing} {missing === 1 ? "decision is" : "decisions are"} for rows that no longer exist.
          </p>
        )}
        {error && <p role="alert">{error}</p>}
        {all.length > 0 && (
          <label className="fix-search">
            Search your decisions{" "}
            <input
              type="search"
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setShown(DECISIONS_PAGE);
              }}
            />
          </label>
        )}
        {q && found.length === 0 && <p className="muted">No decision matches that search.</p>}
        <ul className="cat-list">
          {found.slice(0, shown).map((d) => (
            <li key={d.key}>
              {d.kind === "row" ? (
                <>
                  {dateLabel(d.row.day)}, {d.row.account}, {d.row.text}, {money(d.row.cents, d.row.currency)}.{" "}
                  {d.row.reason || "left as it is"}
                </>
              ) : (
                <>
                  Account {d.account.account}, {d.account.how}
                  {d.account.reason && `, ${d.account.reason}`}
                </>
              )}
              {d.decided && ` (decided ${dateLabel(d.decided)})`}{" "}
              <Btn
                onClick={() => setAsking(d)}
                disabled={busy}
                label={`Forget decision: ${d.kind === "row" ? d.row.text : d.account.account}`}
              >
                Forget
              </Btn>
            </li>
          ))}
        </ul>
        {found.length > shown && (
          <Btn onClick={() => setShown((n) => n + DECISIONS_PAGE)}>{`Show more (${found.length - shown} left)`}</Btn>
        )}
      </details>
      {asking && (
        <ConfirmDialog
          label="confirm forget"
          confirmLabel="Forget it"
          busy={busy}
          onConfirm={() => forget(asking)}
          onCancel={() => setAsking(null)}
        >
          <p>
            {asking.kind === "row"
              ? `Forget your decision for ${asking.row.text}? cashcast will ask about this row again.`
              : `Forget your decision for ${asking.account.account}? cashcast will ask about this account again, and its rows count again.`}{" "}
            Nothing changes in MoneyWiz.
          </p>
        </ConfirmDialog>
      )}
    </fieldset>
  );
}

/** A link staged from a pair card: the row it starts from and its pair. */
export interface CardLink {
  pair: string;
  line: TransferLine;
}

/** What a pair row can do about its one possible partner: link it, take the pick back, or see why not. */
function LinkOffer({
  p,
  l,
  links,
  refused,
  onLink,
  onUnlink,
}: {
  p: TransferPair;
  l: TransferLine;
  links: Record<string, CardLink>;
  refused: Record<string, string>;
  onLink: (p: TransferPair, l: TransferLine) => void;
  onUnlink?: (gid: string) => void;
}) {
  const j = l.join;
  if (!j) {
    return l.candidates && l.candidates > 1 ? (
      <div className="muted fix-detail">
        {l.candidates} rows could join this one in {p.a === l.account ? p.b : p.a}. Cashcast keeps the transfer open
        until it can identify the right one.
      </div>
    ) : null;
  }
  const mine = links[j.gid];
  const other = `${dateLabel(j.other_day)}, ${j.with}, ${j.other_text}, ${money(j.other_cents, l.currency)}`;
  if (mine) {
    return (
      <div className="fix-detail">
        Will link with {other}. MoneyWiz changes when you apply.
        {j.category && ` This row's category (${j.category}) goes too.`}
        {j.other_category && ` That row's category (${j.other_category}) goes: a transfer has none.`}{" "}
        <Btn onClick={() => onUnlink?.(j.gid)} label={`Undo link: ${j.text}`}>
          Undo link
        </Btn>
      </div>
    );
  }
  return (
    <div className="fix-detail">
      {refused[j.gid] && <span role="alert">{refused[j.gid]} </span>}
      <strong>Possible match</strong> · {other}.{" "}
      <Btn onClick={() => onLink(p, l)} label={`Link rows: ${j.text}`}>
        Link these two rows
      </Btn>
    </div>
  );
}

/** The saved decision covers the entire account group. Keep it separate from transaction links. */
function TransferGroupAction({
  group,
  busy,
  staged,
  onLeave,
  onUndo,
}: {
  group: TransferPair;
  busy: string;
  staged: boolean;
  onLeave: (p: TransferPair) => void;
  onUndo: (p: TransferPair) => void;
}) {
  const { key, rows, lines } = group;
  const pending = { busy: busy === key, disabled: busy !== "" };
  if (!group.open) {
    return (
      <>
        <p>
          {group.ours
            ? "You kept this group as is. MoneyWiz did not change."
            : `Kept with your own note: ${group.accepted}`}
        </p>
        {group.ours && (
          <Btn onClick={() => onUndo(group)} {...pending} label={`Undo for group: ${key}`}>
            Reopen this account group
          </Btn>
        )}
      </>
    );
  }
  if (!rows || rows !== lines.length) return <p>Some transaction details are missing. This group stays open.</p>;
  if (staged) return <p>Preview or undo the selected links before deciding on this group.</p>;
  const scope = rows === 1 ? "this account group" : `all ${rows} transactions`;
  return (
    <details className="fix-more">
      <summary>Options for {scope}</summary>
      <p>
        Cashcast stops asking about {scope}. MoneyWiz stays unchanged. If any entry looks wrong, keep the group open.
      </p>
      <Btn onClick={() => onLeave(group)} {...pending} label={`Keep ${scope} as is: ${key}`}>
        Keep {scope} as is
      </Btn>
    </details>
  );
}

/** The group identifies the accounts to review. Each bank transaction stands on its own. */
export function TransferCards({
  state,
  busy,
  onLeave,
  onUndo,
  links = {},
  linkRefused = {},
  onLink,
  onUnlink,
}: {
  state: TransferState;
  busy: string;
  onLeave: (p: TransferPair) => void;
  onUndo: (p: TransferPair) => void;
  /** Links staged from this card, by the gid of the row they start from. */
  links?: Record<string, CardLink>;
  /** Why the writer refused a link, by that gid. */
  linkRefused?: Record<string, string>;
  onLink?: (p: TransferPair, l: TransferLine) => void;
  onUnlink?: (gid: string) => void;
}) {
  const scrolled = useRef(false);
  // The loading words and the placeholder come from the page's LoadLine.
  if (state.status === "loading") return null;
  if (state.status === "error") return <p role="alert">Could not read the transfer groups: {state.message}</p>;
  const shown = state.pairs.filter((p) => p.open || p.accepted);
  if (shown.length === 0) return <p className="muted">No transfer groups are open.</p>;
  return (
    <ul className="transfer-cards" aria-label="Transfers to check">
      {shown.map((p) => (
        <li
          key={p.key}
          className="panel transfer-card"
          aria-current={hashParam("pair") === p.key ? "true" : undefined}
          ref={(el) => {
            if (el && !scrolled.current && hashParam("pair") === p.key) {
              scrolled.current = true;
              el.scrollIntoView?.({ block: "center" });
            }
          }}
        >
          <h4>
            {p.a} / {p.b}
          </h4>
          <p className="muted">{p.rows === 1 ? "1 transaction" : `${p.rows} transactions`} in this account group</p>
          <ul className="transfer-rows" aria-label={`Rows of ${p.key}`}>
            {p.lines.map((l, i) => (
              // Two identical bank rows are possible, so the position is part of the key.
              <li key={`${i}|${l.day}|${l.account}|${l.cents}|${l.text}`}>
                <strong>
                  {l.cents < 0 ? "Withdrawal" : "Deposit"} · {money(l.cents, l.currency)}
                </strong>
                <div>
                  {l.account} · {dateLabel(l.day)}
                </div>
                {l.bank_description && (
                  <div>
                    <strong>Bank description · {dateLabel(l.bank_description.day)}</strong>
                    <div>{l.bank_description.text}</div>
                  </div>
                )}
                {l.text && l.text !== l.bank_description?.text && (
                  <div className="muted">
                    {l.from_moneywiz ? "MoneyWiz label" : "Imported label"} · {l.text}
                  </div>
                )}
                {!l.bank_description && l.from_moneywiz && (
                  <div className="muted">{l.bank_reason ?? "No unique bank description matched this entry."}</div>
                )}
                {!l.bank_description && l.possible_bank_entry && (
                  <div>
                    <strong>Possible bank entry · {dateLabel(l.possible_bank_entry.day)}</strong>
                    <div>{l.possible_bank_entry.text}</div>
                    <small>Same amount. The recipient is unconfirmed.</small>
                  </div>
                )}
                <TransferEvidence line={l} />
                {p.open && !l.linked && onLink && (
                  <LinkOffer p={p} l={l} links={links} refused={linkRefused} onLink={onLink} onUnlink={onUnlink} />
                )}
              </li>
            ))}
          </ul>
          <TransferGroupAction
            group={p}
            busy={busy}
            staged={Object.values(links).some((link) => link.pair === p.key)}
            onLeave={onLeave}
            onUndo={onUndo}
          />
        </li>
      ))}
    </ul>
  );
}

const when = (m: FixMatch) => `${dateLabel(m.day)}, ${m.account}, ${m.text}, ${money(m.cents, m.currency)}`;

const abs$ = (cents: number, currency: string) => money(Math.abs(cents), currency);
/**
 * The other row of a probable move, when one click can link it: the engine's proven pair
 * (`suggested = "transfer"`, `matched` is the partner), or the one other side the headline names.
 */
export function moveMate(r: FixRow): FixMatch | null {
  if (r.story?.card && r.story.card.kind !== "proven-transfer") return null;
  if (r.suggested === "transfer") return r.matched?.gid ? r.matched : null;
  const s = r.story;
  if (!s || s.usual || r.suggested || (r.group === "refund-in-income" && r.matched)) return null;
  const first = s.others.find((o) => !o.linked);
  return first?.gid && first.linkable ? first : null;
}

/** True when the headline already names the other side, so no second line repeats it. */
function namesOtherSide(r: FixRow): boolean {
  const s = r.story;
  if (!s || s.usual) return false;
  if (r.group === "refund-in-income" && r.matched) return true;
  if (r.suggested === "transfer" && r.why) return true;
  return !r.suggested && s.others.some((o) => !o.linked);
}

const TRANSFER_LIKE = /transfer|xfer|payment|e-?transfer|deposit to|withdrawal to/i;

/**
 * The conclusion first: what the row probably is, and the proof in the same sentence. "Probably" is
 * said only when the evidence follows. With no evidence the line says so.
 */
export function headline(r: FixRow, home = "CAD"): string {
  const s = r.story;
  if (s?.card) return s.card.sentence;
  if (!s) {
    if (r.suggested !== "transfer" || !r.why) return "";
    const w = r.why.trim().replace(/\.$/, "");
    return /^probably/i.test(w) ? `${w}.` : `Probably one move: ${w}.`;
  }
  const u = s.usual;
  const total = s.before_counts.reduce((n, c) => n + c.count, 0);
  const first = s.others.find((o) => !o.linked);
  if (u) {
    const mine = abs$(r.cents, r.currency);
    return u.usual_cents
      ? `${u.category} is ${money(u.total_cents, home)} in ${u.period}; a usual month is ${money(u.usual_cents, home)}. This row is ${mine} of it.`
      : `${u.category} is ${money(u.total_cents, home)} in ${u.period}. This row is ${mine} of it.`;
  }
  if (r.group === "refund-in-income" && r.matched) {
    return `Probably a refund for ${r.matched.text}, bought ${dateLabel(r.matched.day)} for ${abs$(r.matched.cents, r.matched.currency)}.`;
  }
  if (r.suggested === "transfer" && r.why) {
    const w = r.why.trim().replace(/\.$/, "");
    return /^probably/i.test(w) ? `${w}.` : `Probably one move: ${w}.`;
  }
  if (first) {
    const side = first.cents < 0 ? `left ${first.account}` : `came in to ${first.account}`;
    const mine = r.cents > 0 ? "came in here" : "left here";
    return `Probably one move: ${abs$(first.cents, first.currency)} ${side} on ${dateLabel(first.day)} and ${abs$(r.cents, r.currency)} ${mine} on ${dateLabel(r.day)}.`;
  }
  if (r.suggested && r.suggested !== "transfer") {
    const c = s.before_counts.find((x) => x.category === r.suggested)?.count;
    return c
      ? `Probably ${r.suggested}: ${c} of ${total} earlier rows from ${reviewPayee(r) || r.text} are.`
      : `Probably ${r.suggested}${r.why ? `: ${r.why}` : ""}.`;
  }
  if (r.why) return `Held: ${r.why}.`;
  const elsewhere = s.others.find((o) => o.linked);
  if (total === 0 && elsewhere) {
    return `${abs$(elsewhere.cents, elsewhere.currency)} ${elsewhere.cents < 0 ? "left" : "came into"} ${elsewhere.account} on ${dateLabel(elsewhere.day)}. MoneyWiz already links that money to ${elsewhere.linked}.`;
  }
  if (total === 0) {
    return "cashcast cannot tell what this is: no earlier row from this payee and no matching row in another account.";
  }
  return "cashcast cannot pick one answer: the earlier rows from this payee are in several categories.";
}

/**
 * The conclusion, then the proof at normal size. Short facts show at once; the longer lists sit behind
 * "Show more". Every line is a fact from MoneyWiz.
 */
export function Story({ r, home = "CAD" }: { r: FixRow; home?: string }) {
  const s = r.story;
  if (!s) {
    const h = headline(r, home);
    if (h) return <div className="fix-headline">{h}</div>;
    return r.matched ? <div className="muted fix-detail">Matched: {matchLine(r.matched)}</div> : null;
  }
  const u = s.usual;
  const first = s.others.find((o) => !o.linked);
  const total = s.before_counts.reduce((n, c) => n + c.count, 0);
  const known = s.before_counts.filter((c) => c.category !== "no category");
  const mentioned = r.suggested && s.before_counts.some((c) => c.category === r.suggested);
  const looksLikeMove = TRANSFER_LIKE.test(r.text);
  const nothingToSuggest = !r.suggested && known.length === 0;
  const effects = s.card
    ? s.card.choices.map((c) => ({ choice: `${c.label}|${c.other_gid ?? ""}`, text: `${c.label}: ${c.effect}` }))
    : (s.effects ?? []);
  const more = s.others.length > 0 || s.before.length > 0 || effects.length > 0 || (u?.biggest.length ?? 0) > 0;
  return (
    <div className="fix-story">
      <div className="fix-headline">{headline(r, home)}</div>
      {namesOtherSide(r) ? null : first ? (
        <div className="fix-detail">
          The other side: {when(first)}. This row: {dateLabel(r.day)}, {r.account}, {abs$(r.cents, r.currency)}.
        </div>
      ) : (
        s.no_other && (looksLikeMove || nothingToSuggest) && <div className="fix-detail">{s.no_other}</div>
      )}
      {!mentioned && known.length > 0 && (
        <div className="fix-detail">
          Same payee before:{" "}
          {known
            .slice(0, 3)
            .map((c) => `${c.category} ×${c.count}`)
            .join(", ")}{" "}
          (of {total}).
        </div>
      )}
      {more && (
        <details className="fix-more print-detail">
          <summary>Show more</summary>
          {s.others.length > 0 && (
            <ul aria-label="Other possible sides">
              {s.others.map((o) => (
                <li key={`${o.account}-${o.day}-${o.text}`}>
                  {when(o)}
                  {o.linked ? ` (already a transfer with ${o.linked})` : ""}
                </li>
              ))}
            </ul>
          )}
          {s.before.length > 0 && (
            <ul aria-label="Same payee before">
              {s.before.map((b) => (
                <li key={`${b.day}-${b.cents}-${b.category}`}>
                  {dateLabel(b.day)}, {money(b.cents, b.currency)}, {b.category}
                </li>
              ))}
            </ul>
          )}
          {u && u.biggest.length > 0 && (
            <ul aria-label="Biggest rows">
              {u.biggest.map((b) => (
                <li key={`${b.day}-${b.account}-${b.text}-${b.cents}`}>{when(b)}</li>
              ))}
            </ul>
          )}
          <ul aria-label="What each choice does">
            {effects.map((e) => (
              <li key={e.choice}>{e.text}</li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}

/** Rows that need a category decision, one pick each, applied in one batch through `moneywiz edit`. */
export function FixCategories({
  user,
  api = realApi,
  onChanged,
}: { user: string; api?: FixCategoriesApi; onChanged?: () => void }) {
  const read = useRead(`fix|${user}`, (signal) => api.load(user, signal), { route: "/api/fix-categories" });
  const tRead = useRead(`transfers|${user}`, (signal) => api.transfers(user, signal), {
    route: "/api/open-transfers",
  });
  const data = read.data ?? null;
  const categoryRead = useRead(`fix-categories|${user}`, (signal) => api.categories(user, signal));
  const { storedCats, storedKinds, storedChoices } = useMemo(() => {
    const c = categoryRead.data;
    const categories =
      !c || c.error
        ? []
        : c.categories.flatMap((c) => {
            const kinds = c.kinds?.length ? c.kinds : [c.kind];
            // Same-type twins cannot be targeted by name. Never choose one arbitrarily.
            return kinds
              .filter((k) => kinds.indexOf(k) === kinds.lastIndexOf(k))
              .map((kind) => ({ path: c.path, kind }));
          });
    const paths = new Set(categories.map((x) => x.path));
    const counts = new Map<string, number>();
    for (const x of categories) counts.set(x.path, (counts.get(x.path) ?? 0) + 1);
    const choices = new Map<string, Decision>();
    const labels = categories.map(({ path, kind }) => {
      let label = path;
      if (counts.get(path) !== 1 && kind !== "unknown") {
        label = `${path} · ${kind}`;
        while (paths.has(label)) label += " ·";
        choices.set(label, { kind: "set", category: path, categoryKind: kind });
      }
      return [label, kind] as const;
    });
    return {
      storedCats: [...new Set(labels.map(([label]) => label))],
      storedKinds: Object.fromEntries(labels) as Record<string, string>,
      storedChoices: choices,
    };
  }, [categoryRead.data]);
  const [error, setError] = useState("");
  // A link such as `#/fixcategories?group=transfers-to-check&pair=A%20%2F%20B` opens that group and marks that pair.
  const [filter, setGroup] = useState(() => hashParam("group"));
  const [year, setYear] = useState("");
  const [sort, setSort] = useState<"newest" | "oldest">("newest");
  const [limit, setLimit] = useState(PAGE);
  const [active, setActive] = useState(0);
  const [review, setReview] = useState(false);
  /** False: one card at a time. True: the table of every row. */
  const [allRows, setAllRows] = useState(false);
  const [revision, setRevision] = useState(0);
  const batch = useRef<HTMLDivElement>(null);
  const [acceptOpen, setAcceptOpen] = useState(false);
  const [unticked, setUnticked] = useState<Set<number>>(new Set());
  const [decisions, setDecisions] = useState<Record<string, Decision>>({});
  const [picker, setPicker] = useState<{ pk: number; transfer: boolean } | null>(null);
  const [preview, setPreview] = useState<string | null>(null);
  const [busy, setBusy] = useState("");
  const [result, setResult] = useState<ActionResult | null>(null);
  // Once MoneyWiz verifies a write, a retry must only save the review decisions.
  const [retry, setRetry] = useState<{ request: FixStageRequest; verified: ActionResult } | null>(null);
  const [accountPicks, setAccountPicks] = useState<Record<string, "count" | "leave" | "remove">>({});
  const [removing, setRemoving] = useState("");
  const [accountsFile, setAccountsFile] = useState("");
  const [transfers, setTransfers] = useState<TransferState>({ status: "loading" });
  const [tBusy, setTBusy] = useState("");
  const [tError, setTError] = useState("");
  const [refused, setRefused] = useState<Record<string, string>>({});
  const [cardLinks, setCardLinks] = useState<Record<string, CardLink>>({});
  const [cardRefused, setCardRefused] = useState<Record<string, string>>({});
  /** The digest of the files the preview read; apply changes nothing else. */
  const previewed = useRef<string | undefined>(undefined);
  /** True while Apply writes: no pick, undo or preview may change the batch. */
  const applying = useRef(false);
  /** Counts pick changes: a preview that a change overtook is thrown away. */
  const version = useRef(0);
  const clearing = useRef<Promise<unknown>>(Promise.resolve());
  /** The staged file must never hold a pick the page no longer shows: empty it after any change. */
  const clearStaged = useCallback(() => {
    if (!takeStaged(user)) return;
    clearing.current = api.stage(user, { edits: [], accepted: [], replace: true }).catch((e) => {
      markStaged(user);
      setError(e instanceof Error ? e.message : String(e));
    });
  }, [user, api]);
  /** The person whose picks were restored: picks are saved only for that person. */
  const [restoredFor, setRestoredFor] = useState("");
  const [keptNote, setKeptNote] = useState("");
  const box = useRef<HTMLFieldSetElement>(null);

  // The rows arrived: restore the saved picks once per person before saving any drafts.
  useEffect(() => {
    const d = read.data;
    if (!d) return;
    if (restoredFor !== user && !d.error) {
      setRestoredFor(user);
      // A file staged before a reload can hold picks this page does not show.
      clearStaged();
      const kept = restorePicks(user, d.rows);
      setDecisions(kept.decisions);
      const many = (n: number) => `${n} ${n === 1 ? "pick" : "picks"}`;
      setKeptNote(
        [
          kept.restored > 0 ? `Restored ${many(kept.restored)} from your last visit.` : "",
          kept.dropped > 0 ? `${many(kept.dropped)} dropped because the row changed or left the list.` : "",
        ]
          .filter(Boolean)
          .join(" "),
      );
    }
  }, [read.data, user, clearStaged, restoredFor]);
  // Keep the picks on this computer, so a reload does not lose them.
  useEffect(() => {
    if (restoredFor === user && data && !data.error) savePicks(user, data.rows, decisions);
  }, [user, data, decisions, restoredFor]);

  // Wait for the outcome to render before scrolling. The preview never confirms a write.
  useEffect(() => {
    if (preview !== null || result || error) batch.current?.scrollIntoView?.({ block: "center" });
  }, [preview, result, error]);

  // Keep the current person and the batch mounted while the writer is active.
  useEffect(() => {
    if (busy !== "apply") return;
    const href = location.href;
    const state = history.state;
    const nav = document.querySelectorAll<HTMLElement>(
      ".app > .sidebar:not([inert]), .app > main > .session-return:not([inert])",
    );
    for (const control of nav) control.inert = true;
    const warn = (event: BeforeUnloadEvent) => event.preventDefault();
    const stay = (event: HashChangeEvent) => {
      event.stopImmediatePropagation();
      history.replaceState(state, "", href);
    };
    window.addEventListener("beforeunload", warn);
    window.addEventListener("hashchange", stay, true);
    return () => {
      for (const control of nav) control.inert = false;
      window.removeEventListener("beforeunload", warn);
      window.removeEventListener("hashchange", stay, true);
    };
  }, [busy]);
  // The pair list follows its own read; the card list stays what the page last knew until it ends.
  useEffect(() => {
    const t = tRead.data;
    if (t) setTransfers(t.error ? { status: "error", message: t.error } : { status: "ready", pairs: t.pairs });
    else if (tRead.loading) setTransfers({ status: "loading" });
  }, [tRead.data, tRead.loading]);

  const rows = data?.rows ?? [];
  const entries = useMemo(() => matchingEntries(rows), [rows]);
  const gifts = !tRead.loading && !tRead.error && !tRead.data?.error ? (tRead.data?.gifts ?? []) : [];
  const shownTransfers = transfers.status === "ready" ? transfers.pairs.filter((p) => p.open || p.accepted).length : 1;
  const groups = data?.groups.filter((g) => g.status === "needs-decision") ?? [];
  const chosen = groups.some((g) => g.word === filter) || filter === TRANSFERS;
  const group = chosen ? filter : groups.length === 1 && !shownTransfers ? groups[0].word : "";
  const inGroup = useMemo(() => (group ? rows.filter((r) => r.group === group) : rows), [rows, group]);
  const groupYears = useMemo(() => [...new Set(inGroup.map((r) => r.day.slice(0, 4)))].sort().reverse(), [inGroup]);
  // The year filter and the sort apply to the table; the group panels below see the whole group.
  const shown = useMemo(() => {
    const list = year ? inGroup.filter((r) => r.day.startsWith(year)) : [...inGroup];
    const way = sort === "newest" ? -1 : 1;
    return list.sort((a, b) => way * (a.day < b.day ? -1 : a.day > b.day ? 1 : a.pk - b.pk));
  }, [inGroup, year, sort]);
  const drawn = useMemo(() => shown.slice(0, limit), [shown, limit]);
  const pairs = useMemo(() => pairMoves(inGroup.filter((r) => r.group === "own-move-candidate")), [inGroup]);
  const buckets = useMemo(() => monthBuckets(inGroup.filter((r) => r.group === "outlier-month")), [inGroup]);
  const done = rows.filter((r) => decisions[key(r)]).length;
  const row = shown[Math.min(active, Math.max(shown.length - 1, 0))];

  if (!data) {
    return (
      <section>
        <h2>Fix categories on transactions</h2>
        <LoadLine
          read={read}
          what="Reading your MoneyWiz rows and bank files"
          failed="Could not read your MoneyWiz rows."
          minHeight="20rem"
        />
        {error && <p role="alert">{error}</p>}
      </section>
    );
  }
  if (data.error) {
    return (
      <section>
        <h2>Fix categories on transactions</h2>
        <p role="alert">MoneyWiz is not ready: {data.error}</p>
        <p className="muted">
          Set it up with <code>connectors/playbooks/moneywiz.md</code>, then reload this page.
        </p>
      </section>
    );
  }

  const edits: FixEdit[] = rows.flatMap((r) => {
    const d = decisions[key(r)];
    const base = { gid: r.gid, account: r.account, day: r.day, cents: r.cents, text: r.text };
    if (d?.kind === "set")
      return [
        {
          ...base,
          category: d.category,
          ...(d.create ? { create_category: true } : {}),
          ...(d.categoryKind ? { category_kind: d.categoryKind } : {}),
        },
      ];
    if (d?.kind === "delete") return [{ ...base, category: "", delete: true, copy_of: d.copy_of }];
    if (d?.kind === "transfer" && d.false_gid) {
      return [{ ...base, category: "", relink_from: d.account, other_gid: d.other_gid, false_gid: d.false_gid }];
    }
    if (d?.kind === "transfer" && !d.partner) {
      return [{ ...base, category: "", transfer_with: d.account, ...(d.other_gid ? { other_gid: d.other_gid } : {}) }];
    }
    return [];
  });
  for (const [gid, c] of Object.entries(cardLinks)) {
    const j = c.line.join;
    if (j) {
      edits.push({
        gid,
        account: j.account,
        day: j.day,
        cents: j.cents,
        text: j.text,
        category: "",
        transfer_with: j.with,
        other_gid: j.other_gid,
      });
    }
  }
  const offAccounts = (data.off_net_worth_accounts ?? []).filter((a) => a.needs_decision);
  const countAccounts = offAccounts.filter((a) => accountPicks[a.account] === "count");
  const leaveAccounts = offAccounts.filter((a) => accountPicks[a.account] === "leave");
  const removeAccounts = offAccounts.filter((a) => accountPicks[a.account] === "remove");
  const changes = edits.length + countAccounts.length;
  const accepted = rows.flatMap((r) => {
    const d = decisions[key(r)];
    // A transfer is applied, never only remembered: the check keeps asking until MoneyWiz holds the link.
    if (!d || d.kind !== "leave" || !r.gid) return [];
    return [{ gid: r.gid, reason: d.reason }];
  });

  const showView = (next: { group?: string; year?: string; sort?: "newest" | "oldest" }) => {
    if (next.group !== undefined) setGroup(next.group);
    setAcceptOpen(false);
    if (next.year !== undefined) setYear(next.year);
    if (next.sort !== undefined) setSort(next.sort);
    setLimit(PAGE);
    setActive(0);
    setPicker(null);
  };
  /** Draw enough rows to include row number `i`. */
  const reveal = (i: number) => setLimit((l) => (i >= l ? Math.ceil((i + 1) / PAGE) * PAGE : l));
  const touch = () => {
    version.current += 1;
    setError(busy === "preview" ? "Your choices changed. Preview again to include your latest answers." : "");
    clearStaged();
    setPreview(null);
    setResult(null);
  };
  /** Takes saved decisions back: the rows or accounts ask again. The list is read again from the server. */
  const forgetDecision = async (req: Pick<FixStageRequest, "reopen" | "reopen_accounts">) => {
    if (applying.current) return;
    await api.stage(user, { edits: [], accepted: [], ...req });
    read.reload();
    categoryRead.reload();
    onChanged?.();
  };
  const pickAccount = (account: string, pick: "count" | "leave" | "remove" | null) => {
    if (applying.current) return;
    setAccountPicks((all) => {
      const { [account]: _gone, ...rest } = all;
      return pick ? { ...rest, [account]: pick } : rest;
    });
    touch();
  };
  const decideMany = (list: FixRow[], d: (r: FixRow) => Decision) => {
    if (applying.current) return;
    setDecisions((all) => {
      const next = { ...all };
      for (const r of list) if (!next[key(r)]) next[key(r)] = d(r);
      return next;
    });
    touch();
  };
  /** After a pick the button that had focus is gone: put focus back on the list so the keys keep working. */
  const keepFocus = () => {
    setTimeout(() => box.current?.focus(), 0);
  };
  const decide = (r: FixRow, d: Decision) => {
    if (applying.current) return;
    setDecisions((all) => ({ ...all, [key(r)]: d }));
    setRefused(({ [key(r)]: _gone, ...rest }) => rest);
    setPicker(null);
    touch();
    // Move on to the next row with no pick, so Enter can keep going.
    const next = shown.findIndex((x, i) => i > shown.indexOf(r) && !decisions[key(x)]);
    if (next >= 0) {
      setActive(next);
      reveal(next);
    }
    keepFocus();
  };
  /** One pick links the row with `o`. When `o` is itself a row on this page, both rows settle together. */
  const linkRow = (r: FixRow, o: FixMatch) => {
    if (applying.current) return;
    // A partner that already has a pick: the link replaces it, and undo gives it back.
    // A partner already in another link is not touched: the writer refuses the second use.
    const mate = rows.find((x) => x.gid === o.gid && x.pk !== r.pk && decisions[key(x)]?.kind !== "transfer");
    decide(r, { kind: "transfer", account: o.account, other_gid: o.gid, pair: mate?.pk });
    if (mate) {
      const was = decisions[key(mate)];
      setDecisions((all) => ({
        ...all,
        [key(mate)]: { kind: "transfer", account: r.account, partner: true, pair: r.pk, ...(was ? { was } : {}) },
      }));
    }
  };
  const undo = (r: FixRow) => {
    if (applying.current) return;
    setDecisions((all) => {
      const { [key(r)]: mine, ...rest } = all;
      if (mine?.kind === "transfer") {
        // A pick the link replaced comes back.
        if (mine.was) rest[key(r)] = mine.was;
        // A linked pair is one decision: undoing one row takes back both.
        if (mine.pair !== undefined) {
          const other = rest[String(mine.pair)];
          delete rest[String(mine.pair)];
          if (other?.kind === "transfer" && other.was) rest[String(mine.pair)] = other.was;
        }
      }
      return rest;
    });
    touch();
    keepFocus();
  };
  // "Same for all" stays inside the group and counts only rows still open. A link is never copied: it names one row.
  const sameRows = (r: FixRow) => {
    const selected = decisions[key(r)];
    if (selected?.kind === "set" && ["Gift for investing", "Untracked investment transfer"].includes(selected.category))
      return [];
    return inGroup.filter(
      (x) => x.group === r.group && x.pk !== r.pk && payee(r) && payee(x) === payee(r) && !decisions[key(x)],
    );
  };
  const sameAll = (r: FixRow) => {
    if (applying.current) return;
    const d = decisions[key(r)];
    // A delete is never copied either: each one needs its own bank proof.
    if (!d || d.kind === "transfer" || d.kind === "delete") return;
    setDecisions((all) => {
      const next = { ...all };
      for (const x of sameRows(r)) if (!next[key(x)]) next[key(x)] = d;
      return next;
    });
    touch();
    keepFocus();
  };
  const sameCount = (r: FixRow) => sameRows(r).length;
  /** True when the link took the place of a pick on the partner row. */
  const replaced = (d: Decision) => {
    const other = d.kind === "transfer" && d.pair !== undefined ? decisions[String(d.pair)] : undefined;
    return other?.kind === "transfer" && !!other.was;
  };

  const openPicker = (r: FixRow, transfer = false) => {
    setPicker({ pk: r.pk, transfer });
    setActive(shown.indexOf(r));
  };
  // Pending categories belong to this person's browser picks. Undoing the last use removes the draft.
  const sharedChoices = new Map(storedChoices);
  const catKinds = { ...storedKinds };
  const cats = [...storedCats];
  for (const d of Object.values(decisions)) {
    if (d.kind !== "set" || !d.create || !d.categoryKind || cats.includes(d.category)) continue;
    cats.push(d.category);
    catKinds[d.category] = d.categoryKind;
    sharedChoices.set(d.category, d);
  }
  const catalog = cats.map((label) => {
    const choice = sharedChoices.get(label);
    return {
      label,
      kind: catKinds[label],
      draft: !storedCats.includes(label),
      path: choice?.kind === "set" ? choice.category : label,
    };
  });
  const pickCategory = (r: FixRow, label: string) =>
    decide(r, sharedChoices.get(label) ?? { kind: "set", category: label });
  const create = (r: FixRow, category: string, categoryKind: CategoryKind) =>
    decide(r, { kind: "set", category, categoryKind, create: true });
  const transferPicker = (r: FixRow, cancel: () => void, advance: (gid?: string) => void) => {
    const others = linkables(r);
    const incoming = r.cents > 0;
    const name = incoming ? "Gift for investing" : "Untracked investment transfer";
    const kind = incoming ? "income" : "expense";
    const existing = catalog.filter((c) => categoryKey(c.path) === categoryKey(name));
    const match = existing.find((c) => c.kind === kind && c.path === name);
    return (
      <div className="fix-transfer">
        <strong>{incoming ? "Where did the money come from?" : "Where did the money go?"}</strong>
        {others.length === 0 ? (
          <p>
            No equal and opposite row in your other accounts within 4 days. If you track both accounts, import the other
            account and check again.
          </p>
        ) : (
          <>
            <p>Choose the other side of this same move. Applying links both rows and removes their categories.</p>
            {others.map((o) => (
              <Btn
                key={o.gid}
                onClick={() => {
                  linkRow(r, o);
                  advance(o.gid);
                }}
              >
                Link with {o.account}, {dateLabel(o.day)}, {money(o.cents, o.currency)} {o.currency}
                {o.category && ` · ${o.category}`}
              </Btn>
            ))}
          </>
        )}
        <a href="#/banksync">Open Bank sync to check imports</a>
        <strong>Only one side is tracked</strong>
        <p>
          {incoming
            ? "Choose this only for a gift you received to invest. Record the later investment separately."
            : "Use this for money you moved to an investment account outside Cashcast. Record any gift separately on the incoming row."}
        </p>
        <p>
          MoneyWiz keeps one row under “{name}”. Cashcast keeps the cash movement out of earned income and spending. No
          account or linked row is added.
        </p>
        {existing.length && !match ? (
          <p role="alert">Check the existing category type in Categories before using this option.</p>
        ) : (
          <Btn
            onClick={() => {
              if (match) pickCategory(r, match.label);
              else create(r, name, kind);
              advance();
            }}
          >
            {incoming ? "Gift received for investing" : "Sent to an untracked investment account"}
          </Btn>
        )}
        <Btn onClick={cancel}>Cancel</Btn>
      </div>
    );
  };
  /** Categories that fit the query. With no query, the kind that fits the sign of the row comes first. */
  const matches = (query: string, forRow?: FixRow) => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    const hit = cats.filter((c) => words.every((w) => c.toLowerCase().includes(w)));
    if (words.length > 0 || !forRow) return hit.slice(0, 8);
    const want = forRow.cents > 0 ? "income" : "expense";
    const likely = hit.filter((c) => catKinds[c] === want);
    return [...likely, ...hit.filter((c) => catKinds[c] !== want)].slice(0, 8);
  };

  /** One card at a time needs the engine's card on every row of the group. */
  const hasCards = inGroup.length > 0 && inGroup.every((r) => r.story?.card);
  const cards = hasCards && !allRows;
  /** A row whose card says delete or move the link: never settled in bulk. */
  const removes = (r: FixRow) => {
    const first = r.story?.card?.choices[0]?.action;
    return first === "delete" || first === "relink";
  };
  /**
   * The rows one click can settle together: on the cards the sure ones; in the table the rows with a
   * category suggestion (a link is never bulk-accepted there).
   */
  const suggestible = cards
    ? inGroup.filter((r) => {
        const card = r.story?.card;
        const first = card?.choices[0]?.action;
        return card?.confidence === "sure" && !removes(r) && first !== "later" && !decisions[key(r)];
      })
    : shown.filter((r) => r.suggested && r.suggested !== "transfer" && !removes(r) && !decisions[key(r)]);
  const proposed = (r: FixRow) => (cards ? (r.story?.card?.recommendation as string) : (r.suggested as string));
  /** A card button becomes a pick: the same picks the table makes. */
  const choose = (r: FixRow, c: FixChoice) => {
    if (c.action === "category") decide(r, { kind: "set", category: c.category as string });
    else if (c.action === "leave") decide(r, { kind: "leave", reason: c.reason as string });
    else if (c.action === "delete") decide(r, { kind: "delete", copy_of: c.other_gid as string });
    else if (c.action === "relink") {
      decide(r, { kind: "transfer", account: c.account as string, other_gid: c.other_gid, false_gid: c.false_gid });
    } else if (c.action === "link") {
      const other = r.story?.others.find((o) => o.gid === c.other_gid);
      if (other) linkRow(r, other);
    }
  };
  /** The pick of a row in plain words, or "" when it has none. */
  const picked = (r: FixRow) => {
    const d = decisions[key(r)];
    if (!d) return "";
    if (d.kind === "set") return d.category.replace(/\//g, " > ") + (d.categoryKind ? ` · ${d.categoryKind}` : "");
    if (d.kind === "delete") return "Delete this second copy";
    if (d.kind === "transfer") return d.false_gid ? `Move the link from ${d.account}` : `Transfer with ${d.account}`;
    return d.reason === "leave as is" ? "Leave as is" : d.reason;
  };
  const finish = () => {
    void doPreview();
  };
  const ticked = suggestible.filter((r) => !unticked.has(r.pk));
  const openAccept = () => {
    setUnticked(new Set());
    setAcceptOpen(true);
  };
  const toggleAccept = (pk: number) =>
    setUnticked((u) => {
      const next = new Set(u);
      if (!next.delete(pk)) next.add(pk);
      return next;
    });
  const useAccepted = () => {
    if (cards) {
      // A link settles two rows: the second one is not picked again.
      const taken = new Set<string>();
      for (const r of ticked) {
        const c = r.story?.card?.choices[0];
        if (!c || taken.has(r.gid)) continue;
        if (c.other_gid) taken.add(c.other_gid);
        choose(r, c);
      }
    } else decideMany(ticked, (r) => ({ kind: "set", category: r.suggested as string }));
    setAcceptOpen(false);
  };
  /** Review mode: move to the next or the previous row without deciding. */
  const skip = () => setActive(Math.min(shown.length - 1, (row ? shown.indexOf(row) : 0) + 1));
  const back = () => setActive(Math.max(0, (row ? shown.indexOf(row) : 0) - 1));
  const onKey = (e: KeyboardEvent<HTMLFieldSetElement>) => {
    const t = e.target as HTMLElement;
    if (t.closest("input, select, textarea, button, summary") || picker || !row) return;
    const k = e.key;
    if (k === "ArrowDown" || k === "j") {
      const n = Math.min(shown.length - 1, shown.indexOf(row) + 1);
      setActive(n);
      reveal(n);
    } else if (k === "ArrowUp" || k === "k") setActive(Math.max(0, shown.indexOf(row) - 1));
    else if (review && (k === "s" || k === "ArrowRight")) skip();
    else if (review && (k === "b" || k === "ArrowLeft")) back();
    else if (k === "Enter") {
      if (decisions[key(row)]) return;
      const mate = moveMate(row);
      if (row.suggested === "transfer") {
        if (mate) linkRow(row, mate);
        else openPicker(row, true);
      } else if (row.suggested) decide(row, { kind: "set", category: row.suggested });
      else openPicker(row);
    } else if (k === "c") openPicker(row);
    else if (k === "l") decide(row, { kind: "leave", reason: "leave as is" });
    else if (k === "n" && row.group === "refund-in-income") decide(row, { kind: "leave", reason: "not a refund" });
    else if (k === "t") {
      const mate = moveMate(row);
      if (mate) linkRow(row, mate);
      else openPicker(row, true);
    } else if (k === "u") undo(row);
    else return;
    e.preventDefault();
  };

  const guard = async (what: string, work: () => Promise<void>) => {
    setBusy(what);
    setError("");
    try {
      await work();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy("");
    }
  };
  const payload = (final: boolean): FixStageRequest => ({
    ...(final ? {} : { replace: true }),
    edits: final ? [] : edits,
    accepted: final ? accepted : [],
    ...(final
      ? {
          accepted_accounts: leaveAccounts.map((a) => ({ account: a.account, reason: "stop asking" })),
          ...(removeAccounts.length > 0
            ? { not_tracked: removeAccounts.map((a) => ({ account: a.account, reason: "remove from totals" })) }
            : {}),
        }
      : { accounts: countAccounts.map((a) => ({ name: a.account, net_worth: true })) }),
  });
  /**
   * The writer refuses a link it cannot make ("row #N: reason"). Show each reason at its row, keep the
   * row open, and take the pick back out of the edits file so it is not refused again.
   */
  const refuseLinks = async (output: string): Promise<boolean> => {
    const refusedAt = version.current;
    const found: Record<string, string> = {};
    const forget: NonNullable<FixStageRequest["forget"]> = [];
    const drop: string[] = [];
    const unplaced: string[] = [];
    const cardFound: Record<string, string> = {};
    const cardDrop: string[] = [];
    for (const m of output.matchAll(/row #(\d+): (.+)/g)) {
      const reason = m[2].trim().replace(/\.$/, "");
      const at = Number(m[1]) - 1;
      const pick = at >= 0 ? edits[at] : undefined;
      const card = pick && cardLinks[pick.gid];
      if (card && pick) {
        cardFound[pick.gid] = `Not linked: ${reason}. The rows stay open.`;
        cardDrop.push(pick.gid);
        forget.push({ gid: pick.gid, account: pick.account, day: pick.day, cents: pick.cents, text: pick.text });
        continue;
      }
      const row = pick && rows.find((x) => x.gid === pick.gid);
      if (!pick || !row) {
        // Not a pick of this page: say so, never drop it.
        unplaced.push(`row #${m[1]}: ${reason}`);
        continue;
      }
      found[key(row)] = reason.includes("set_category names two categories")
        ? "This name is used for both income and expenses. Pick a category and choose the matching type."
        : `${pick.transfer_with ? "Not linked" : "Not changed"}: ${reason}. The row stays open.`;
      if (pick.category) found[key(row)] += ` Your choice was ${pick.category}.`;
      drop.push(key(row));
      forget.push({ gid: pick.gid, account: pick.account, day: pick.day, cents: pick.cents, text: pick.text });
    }
    if (forget.length === 0) return false;
    if (unplaced.length > 0) {
      setError(`MoneyWiz also refused ${unplaced.join("; ")}. That row is not one of this page's picks.`);
    }
    await api.stage(user, { edits: [], accepted: [], forget });
    // A newer choice can replace this pick while the server removes its staged edit.
    if (version.current !== refusedAt) return false;
    setDecisions((all) => {
      const next = { ...all };
      for (const k of drop) {
        const d = next[k];
        delete next[k];
        if (d?.kind === "transfer" && d.pair !== undefined) {
          const partner = next[String(d.pair)];
          if (partner?.kind === "transfer" && partner.was) next[String(d.pair)] = partner.was;
          else delete next[String(d.pair)];
        }
      }
      return next;
    });
    setRefused((all) => ({ ...all, ...found }));
    const first = rows.find((r) => found[key(r)]);
    if (first) {
      showView({ group: first.group, year: "" });
      setRevision((value) => value + 1);
    }
    setCardLinks((all) => Object.fromEntries(Object.entries(all).filter(([g]) => !cardDrop.includes(g))));
    setCardRefused((all) => ({ ...all, ...cardFound }));
    setPreview(null);
    return true;
  };
  const doPreview = () =>
    !applying.current &&
    guard("preview", async () => {
      setResult(null);
      setPreview(null);
      previewed.current = undefined;
      if (changes === 0) {
        setPreview("0 rows will change in MoneyWiz. Your other picks are saved when you apply.");
        return;
      }
      const at = version.current;
      await clearing.current;
      if (version.current !== at) return;
      const staged = await api.stage(user, payload(false));
      markStaged(user);
      // A pick changed while the file was written: the file is stale, so empty it.
      if (version.current !== at) return clearStaged();
      const file = staged.accounts_file ?? "";
      setAccountsFile(file);
      previewed.current = staged.digest;
      const bound: Record<string, string> = staged.digest ? { expect_edits: staged.digest } : {};
      const r = await api.run(
        user,
        "moneywiz",
        { action: "edit", dry_run: true, ...(file ? { accounts_file: file } : {}), ...bound },
        false,
      );
      if (version.current !== at) return;
      // A dry run reports skipped edits in the output even when it exits successfully.
      if (await refuseLinks(r.output)) {
        setError("Some choices could not be previewed. Check the flagged rows and preview again.");
        return;
      }
      if (version.current !== at) return;
      if (/^\d+ problems?; /m.test(r.output)) throw new Error(r.output);
      if (r.exit !== 0) throw new Error(r.output.trim() || `exit ${r.exit}`);
      setPreview(r.output);
    });
  const doApply = () =>
    !applying.current &&
    (preview !== null || retry !== null) &&
    guard("apply", async () => {
      applying.current = true;
      try {
        await apply();
      } catch (e) {
        setPreview(null);
        throw e;
      } finally {
        applying.current = false;
      }
    });
  const apply = async () => {
    let verified = retry?.verified;
    const request = retry?.request ?? payload(true);
    if (!retry && changes > 0) {
      const r = await api.run(
        user,
        "moneywiz",
        {
          action: "edit",
          ...(accountsFile ? { accounts_file: accountsFile } : {}),
          ...(previewed.current ? { expect_edits: previewed.current } : {}),
        },
        true,
      );
      const partial = /^\d+ problems?; |^(?:- )?row #\d+:/m.test(r.output);
      const counts = r.output.match(VERIFIED);
      if (r.exit !== 0 || partial || !counts || Number(counts[1]) === 0 || counts[1] !== counts[2]) {
        setPreview(null);
        setResult({ ...r, exit: 1 });
        await refuseLinks(r.output);
        return;
      }
      verified = r;
      for (const row of rows) {
        if (row.gid && decisions[key(row)]?.kind === "set") {
          request.accepted.push({ gid: row.gid, reason: "Category confirmed in MoneyWiz" });
        }
      }
    }
    if (request.accepted.length || request.accepted_accounts?.length || request.not_tracked?.length) {
      try {
        await api.stage(user, request);
      } catch (e) {
        if (verified) setRetry({ verified, request });
        throw e;
      }
    }
    setRetry(null);
    setRevision((value) => value + 1);
    setResult(
      verified ?? { action: "moneywiz", argv: [], exit: 0, output: "Decisions saved. MoneyWiz was not changed." },
    );
    setDecisions({});
    setRefused({});
    forgetPicks(user);
    setKeptNote("");
    setAccountPicks({});
    setCardLinks({});
    setCardRefused({});
    setPreview(null);
    read.reload();
    categoryRead.reload();
    onChanged?.();
    tRead.reload();
  };

  /** Saves or takes back "leave as it is" for one pair, through the same action an agent runs. The card then shows what the server says. */
  const settleTransfer = async (p: TransferPair, undo: boolean) => {
    setTBusy(p.key);
    setTError("");
    try {
      const r = await api.run(
        user,
        "moneywiz",
        { action: "leave-transfer", pair: p.key, ...(undo ? { undo: true } : {}) },
        true,
      );
      if (r.exit !== 0) throw new Error(r.output.trim() || `exit ${r.exit}`);
      const fresh = await api.transfers(user);
      if (fresh.error) throw new Error(fresh.error);
      setTransfers({ status: "ready", pairs: fresh.pairs });
      const now = fresh.pairs.find((x) => x.key === p.key);
      if (!undo && now?.open)
        throw new Error("This account group is still open. Cashcast could not verify the change.");
      onChanged?.();
    } catch (e) {
      setTError(e instanceof Error ? e.message : String(e));
    } finally {
      setTBusy("");
    }
  };

  const linkFromCard = (p: TransferPair, l: TransferLine) => {
    if (applying.current) return;
    const g = l.join?.gid;
    if (!g) return;
    touch();
    setCardRefused(({ [g]: _gone, ...rest }) => rest);
    setCardLinks((all) => ({ ...all, [g]: { pair: p.key, line: l } }));
  };
  const unlinkFromCard = (g: string) => {
    if (applying.current) return;
    touch();
    setCardLinks(({ [g]: _gone, ...rest }) => rest);
  };

  const ranked = [
    ...(groups.length + Number(shownTransfers > 0) > 1
      ? [
          {
            word: "",
            title: "All groups",
            note: "",
            count: rows.length,
            status: "needs-decision" as const,
            years: undefined,
          },
        ]
      : []),
    ...easiest(groups, rows).map((g) => ({ ...g, title: SHORT[g.word] ?? g.title })),
    ...(shownTransfers > 0
      ? [
          {
            word: TRANSFERS,
            title: "Transfers to check",
            count: transfers.status === "ready" ? transfers.pairs.filter((p) => p.open).length : 0,
            status: "needs-decision" as const,
            note: "Review each transaction separately. Transfers are grouped by account and may be unrelated.",
          },
        ]
      : []),
  ];
  const explained = data.groups.filter((g) => g.status === "explained");
  const current = ranked.find((g) => g.word === group);
  const spanOf = (g: { years?: Record<string, number> }, fallback: string[]) =>
    yearSpan(g.years && Object.keys(g.years).length > 0 ? Object.keys(g.years) : fallback);
  const moreLeft = shown.length - drawn.length;
  const left = rows.length + offAccounts.length - done - Object.keys(accountPicks).length;
  const doneAll = done + Object.keys(accountPicks).length + Object.keys(cardLinks).length;
  const deleteCount = edits.filter((e) => e.delete).length;
  const moveCount = edits.filter((e) => e.relink_from).length;
  const linkCount = edits.filter((e) => e.transfer_with).length;
  const catEdits = edits.filter((e) => !e.transfer_with && !e.delete && !e.relink_from).length;

  return (
    <section className={cards ? "fixcats correction-cards" : "fixcats"}>
      <header className="page-head">
        <h2>Fix categories on transactions</h2>
        <p className="lead">
          Preview checks your choices without changing MoneyWiz. Choose “Back up and apply” to make the changes.
        </p>
      </header>
      {/* While Apply writes, the whole batch is locked. */}
      <fieldset className="fix-lock" disabled={busy === "apply" || !!retry || (result?.exit === 0 && read.refreshing)}>
        <LoadLine
          read={read}
          what="Reading your MoneyWiz rows"
          failed="Could not read your MoneyWiz rows."
          minHeight="0"
        />
        {rows.map((r) => {
          const path = r.proposed_path;
          if (!path || decisions[key(r)]) return null;
          const parent = path.split("/").slice(0, -1).join("/");
          const kind = r.cents > 0 ? "income" : "expense";
          const existing = catalog.filter((c) => categoryKey(c.path) === categoryKey(path));
          const match = existing.find((c) => c.kind === kind);
          const canCreate = !existing.length && catalog.some((c) => c.path === parent && c.kind === kind && !c.draft);
          return (
            <section key={r.gid} className="panel cat-panel" aria-label="Proposed category">
              <h3>{path.replaceAll("/", " › ")}</h3>
              <p>
                {dateLabel(r.day)} · {r.account} · {amount(r)} {r.currency}
              </p>
              <PayeeEvidence row={r} match={entries.get(r.pk)} />
              <p>Current category · {r.category}</p>
              {match ? (
                <Btn onClick={() => pickCategory(r, match.label)}>Use existing category</Btn>
              ) : canCreate ? (
                <Btn primary onClick={() => create(r, path, kind)}>
                  Add this category to my review
                </Btn>
              ) : (
                <p>Check the category name and parent before selecting.</p>
              )}
            </section>
          );
        })}
        {!cards && result?.exit !== 0 && (
          <output className="fix-progress" aria-label="progress">
            <strong>{left} left</strong>, {doneAll} done
          </output>
        )}
        {keptNote && (
          <output className="muted fix-kept" aria-label="kept picks">
            {keptNote}
          </output>
        )}
        {data.decisions > rows.length + offAccounts.length && (
          <details className="muted fix-details">
            <summary>Details</summary>
            The check counts {data.decisions} rows. {rows.length} are listed here
            {offAccounts.length > 0 &&
              `; the others sit in ${offAccounts.length} ${offAccounts.length === 1 ? "account" : "accounts"} you settle under "${SHORT["off-net-worth"]}"`}
            .
          </details>
        )}
        {data.rows_total !== undefined && data.rows_total > rows.length && (
          <p className="muted">
            Showing the newest {rows.length} of {data.rows_total}. Apply these, and the next ones appear.
          </p>
        )}
        {!cards && (
          <fieldset className="fix-groups" aria-label="Reasons">
            {ranked.map((g) => (
              <button
                key={g.word}
                type="button"
                className="fix-btn fix-tab"
                aria-pressed={g.word === group}
                onClick={() => showView({ group: g.word, year: "" })}
              >
                {g.title}{" "}
                <span className="chip">
                  {Math.max(
                    0,
                    g.count - rows.filter((r) => (!g.word || r.group === g.word) && decisions[key(r)]).length,
                  )}
                </span>
                {spanOf(g, g.word === group ? groupYears : []) && (
                  <span className="muted"> {spanOf(g, g.word === group ? groupYears : [])}</span>
                )}
              </button>
            ))}
          </fieldset>
        )}
        {current && !cards && <p className="muted">{current.note}</p>}
        {hasCards && (
          <div className="fix-review-bar">
            {cards && (
              <label className="fixcard-group">
                Group{" "}
                <select
                  className="fix-input"
                  value={group}
                  onChange={(e) => showView({ group: e.target.value, year: "" })}
                >
                  {ranked.map((g) => (
                    <option key={g.word} value={g.word}>
                      {g.title} (
                      {Math.max(
                        0,
                        g.count - rows.filter((r) => (!g.word || r.group === g.word) && decisions[key(r)]).length,
                      )}
                      )
                    </option>
                  ))}
                </select>
              </label>
            )}
            <Btn
              onClick={() => {
                setAllRows((on) => !on);
                setReview(false);
                setAcceptOpen(false);
                setPicker(null);
              }}
            >
              {allRows ? "Decide one at a time" : "See all rows"}
            </Btn>
            {cards && suggestible.length > 0 && !acceptOpen && (
              <Btn
                onClick={openAccept}
              >{`Review ${suggestible.length} sure ${suggestible.length === 1 ? "suggestion" : "suggestions"}`}</Btn>
            )}
          </div>
        )}

        {!cards && suggestible.length > 0 && !acceptOpen && (
          <Btn onClick={openAccept}>
            {`Accept all ${suggestible.length} ${suggestible.length === 1 ? "suggestion" : "suggestions"}`}
          </Btn>
        )}
        {acceptOpen && (
          <fieldset className="panel cat-panel" aria-label="accept preview">
            <h3>Review selected suggestions</h3>
            <p className="muted">Uncheck any rows to leave out. You can still undo your picks before applying them.</p>
            <ul className="cat-list" aria-label="accept summary">
              {summarize(ticked.map((r) => ({ category: proposed(r) }))).map((line) => (
                <li key={line}>{line}</li>
              ))}
              {ticked.length === 0 && <li className="muted">No row is ticked.</li>}
            </ul>
            <ul className="cat-list" aria-label="accept rows">
              {suggestible.map((r) => (
                <li key={r.pk}>
                  <label>
                    <input type="checkbox" checked={!unticked.has(r.pk)} onChange={() => toggleAccept(r.pk)} />{" "}
                    <span>
                      {dateLabel(r.day)}, {r.account}, {reviewPayee(r) || r.text}, {amount(r)}.{" "}
                      <strong>→ {proposed(r)}</strong>
                    </span>
                  </label>
                </li>
              ))}
            </ul>
            <div className="cat-buttons">
              <Btn onClick={useAccepted} disabled={ticked.length === 0}>
                {`Use the ${ticked.length} ${ticked.length === 1 ? "suggestion" : "suggestions"}`}
              </Btn>
              <Btn onClick={() => setAcceptOpen(false)}>Cancel</Btn>
            </div>
          </fieldset>
        )}

        {!cards &&
          group === "outlier-month" &&
          buckets.some((b) => b.rows.some((r) => !decisions[key(r)])) &&
          !(buckets.length === 1 && buckets[0].rows.length <= 1) && (
            <div className="panel cat-panel">
              <h3>Months far above the usual</h3>
              <ul className="cat-list" aria-label="months">
                {buckets
                  .filter((b) => b.rows.some((r) => !decisions[key(r)]))
                  .map((b) => (
                    <li key={b.label}>
                      {b.label}: {b.rows.length} {b.rows.length === 1 ? "row" : "rows"}
                      {b.rows[0]?.story?.usual &&
                        `, ${money(b.rows[0].story.usual.total_cents, data.home ?? "CAD")} in the month${
                          b.rows[0].story.usual.usual_cents
                            ? `; a usual month is ${money(b.rows[0].story.usual.usual_cents, data.home ?? "CAD")}`
                            : ""
                        }`}{" "}
                      <Btn
                        onClick={() => decideMany(b.rows, () => ({ kind: "leave", reason: "this is real" }))}
                        label={`This is real: ${b.label}`}
                      >
                        This is real
                      </Btn>
                    </li>
                  ))}
              </ul>
              <p className="muted">Or fix the rows in the table below, one by one.</p>
            </div>
          )}

        {!cards && pairs.some(([a, b]) => !decisions[key(a)] && !decisions[key(b)]) && (
          <div className="panel cat-panel">
            <h3>Rows that look like one move between your accounts</h3>
            <ul className="cat-list" aria-label="moves">
              {pairs
                .filter(([a, b]) => !decisions[key(a)] && !decisions[key(b)])
                .slice(0, 25)
                .map(([a, b]) => (
                  <li key={a.pk}>
                    <p>
                      {dateLabel(a.day)}, {a.account} ({reviewPayee(a) || a.text}) to {b.account} (
                      {reviewPayee(b) || b.text}), {amount(b)}
                    </p>
                    <Btn
                      onClick={() => {
                        decide(a, { kind: "transfer", account: b.account, other_gid: b.gid, pair: b.pk });
                        decide(b, { kind: "transfer", account: a.account, partner: true, pair: a.pk });
                      }}
                      label={`Yes, one transfer: ${a.account} to ${b.account}`}
                    >
                      Yes, one transfer
                    </Btn>{" "}
                    <Btn
                      onClick={() => {
                        decide(a, { kind: "leave", reason: "two separate rows" });
                        decide(b, { kind: "leave", reason: "two separate rows" });
                      }}
                      label={`No, two separate rows: ${a.account} and ${b.account}`}
                    >
                      No, two separate rows
                    </Btn>
                  </li>
                ))}
            </ul>
            {pairs.length > 25 && (
              <p className="muted">The first 25 of {pairs.length} pairs. Decide these, and the next ones appear.</p>
            )}
            <p className="muted">
              “Yes, one transfer” links both rows after a backup. If the amounts are not equal and opposite, MoneyWiz
              stays unchanged and you see the reason.
            </p>
          </div>
        )}

        {!cards && current && group !== "off-net-worth" && group !== TRANSFERS && (
          <>
            <h3 className="fix-head">
              {current.title}{" "}
              <span className="muted">
                {current.count} {current.count === 1 ? "item" : "items"}
                {spanOf(current, groupYears) && ` · ${spanOf(current, groupYears)}`}
              </span>
            </h3>
            <div className="fix-filters">
              <label>
                Year{" "}
                <select
                  aria-label="Year"
                  className="fix-input"
                  value={year}
                  onChange={(e) => showView({ year: e.target.value })}
                >
                  <option value="">All years</option>
                  {groupYears.map((y) => (
                    <option key={y} value={y}>
                      {y}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Sort by date{" "}
                <select
                  aria-label="Sort"
                  className="fix-input"
                  value={sort}
                  onChange={(e) => showView({ sort: e.target.value as "newest" | "oldest" })}
                >
                  <option value="newest">Newest first</option>
                  <option value="oldest">Oldest first</option>
                </select>
              </label>
              <span className="muted">
                Showing {drawn.length} of {shown.length}
              </span>
            </div>
          </>
        )}
        {!cards && shown.length > 0 && group !== "off-net-worth" && group !== TRANSFERS && (
          <div className="fix-review-bar">
            <Btn onClick={() => setReview((on) => !on)}>{review ? "See all rows" : "Review one by one"}</Btn>
            {review && (
              <>
                <output className="muted" aria-label="review position">
                  {`${(row ? shown.indexOf(row) : 0) + 1} of ${shown.length}${row && shown.indexOf(row) === shown.length - 1 ? " · Last row" : ""}`}
                </output>
                <Btn onClick={back} disabled={!row || shown.indexOf(row) === 0}>
                  Back
                </Btn>
                <Btn onClick={skip} disabled={!row || shown.indexOf(row) >= shown.length - 1}>
                  Skip
                </Btn>
              </>
            )}
          </div>
        )}
        {!cards && review && shown.length > 0 && shown.every((r) => decisions[key(r)]) && (
          <output className="fix-detail" aria-label="review done">
            Every row here has an answer. Open the other groups, or press Preview changes below.
          </output>
        )}
        {!cards && shown.length > 0 && group !== "off-net-worth" && group !== TRANSFERS && (
          <p className="muted fix-keys">
            Arrow keys move between rows. {review && "S skips. B goes back. "}Enter accepts a suggestion. C opens
            categories. L leaves the row as is. {group === "refund-in-income" && "N rules out a refund. "}T links a
            transfer. U undoes.
          </p>
        )}
        {cards && (
          <FixCards
            locked={busy === "apply" || !!retry || (result?.exit === 0 && read.refreshing)}
            key={`${filter}|${revision}`}
            rows={inGroup}
            entries={entries}
            groupTitle={current?.title ?? ""}
            picked={picked}
            refused={refused}
            catKinds={catKinds}
            matches={matches}
            onChoice={choose}
            onCategory={pickCategory}
            catalog={catalog}
            onCreate={create}
            transferPicker={transferPicker}
            onUndo={undo}
          />
        )}
        {!cards && (
          // biome-ignore lint/a11y/noNoninteractiveTabindex: one keyboard region for the row shortcuts (WCAG 2.1.1)
          <fieldset aria-label="Fix rows" className="fix-box" tabIndex={0} ref={box} onKeyDown={onKey}>
            {shown.length === 0 ? (
              group !== "off-net-worth" && group !== TRANSFERS && <p className="muted">Nothing left in this group.</p>
            ) : (
              <TableWrap>
                <table aria-label="Rows to fix">
                  <thead>
                    <tr>
                      <th scope="col">Date</th>
                      <th scope="col">Account</th>
                      <th scope="col" className="fix-why">
                        Payee and why
                      </th>
                      <th scope="col" className="num">
                        Amount
                      </th>
                      <th scope="col">Your pick</th>
                    </tr>
                  </thead>
                  <tbody>
                    {(review && row ? [row] : drawn).map((r) => {
                      const d = decisions[key(r)];
                      const isActive = r === row;
                      return (
                        <tr key={r.pk} className={`${isActive ? "fix-active " : ""}${d ? "fix-done" : ""}`}>
                          <td>{dateLabel(r.day)}</td>
                          <td>{r.account}</td>
                          <td>
                            <PayeeEvidence row={r} match={entries.get(r.pk)} />
                            {r.bank_text && r.bank_text !== reviewPayee(r) && (
                              <div className="muted fix-detail">{r.bank_text}</div>
                            )}
                            {r.text !== reviewPayee(r) && r.text !== r.bank_text && <div>{r.text}</div>}
                            {r.memo && <div className="muted fix-detail">{r.memo}</div>}
                            <div className="muted fix-detail">Now: {r.category || "none"}</div>
                            <Story r={r} home={data.home} />
                            {refused[key(r)] && (
                              <div role="alert" className="fix-detail fix-refused">
                                {refused[key(r)]}
                              </div>
                            )}
                            {!r.suggested && r.why && (
                              <div className="fix-detail">Why cashcast did not settle it: {r.why}</div>
                            )}
                          </td>
                          <td className="num">
                            {amount(r)} <span className="muted">{r.currency || "CAD"}</span>
                          </td>
                          <td>
                            {d ? (
                              <div className="fix-pick">
                                <span className="chip cat-ok">
                                  {d.kind === "set"
                                    ? d.category + (d.categoryKind ? ` · ${d.categoryKind}` : "")
                                    : d.kind === "leave"
                                      ? d.reason
                                      : d.kind === "delete"
                                        ? "delete this row"
                                        : `link with ${d.account}`}
                                </span>
                                <Btn onClick={() => undo(r)} label="Undo pick">
                                  Undo
                                </Btn>
                                {(d.kind === "set" || d.kind === "leave") && sameCount(r) > 0 && (
                                  <Btn onClick={() => sameAll(r)}>
                                    {`Same answer for the ${sameCount(r)} other open ${sameCount(r) === 1 ? "row" : "rows"} from this payee in this list`}
                                  </Btn>
                                )}
                                <span className="muted">
                                  {d.kind === "leave"
                                    ? "Nothing changes in MoneyWiz. The row counts as before; the check stops asking."
                                    : d.kind === "transfer"
                                      ? "MoneyWiz links the two rows when you apply. Until then the row still counts. Choose Preview changes below, then Back up and apply."
                                      : d.kind === "delete"
                                        ? "MoneyWiz removes this row when you apply."
                                        : "MoneyWiz changes the category when you apply."}
                                  {d.kind === "transfer" &&
                                    d.pair !== undefined &&
                                    replaced(d) &&
                                    " This replaces your pick for that row."}
                                </span>
                              </div>
                            ) : picker?.pk === r.pk ? (
                              picker.transfer ? (
                                transferPicker(
                                  r,
                                  () => setPicker(null),
                                  () => {},
                                )
                              ) : (
                                <CategoryPicker
                                  cents={r.cents}
                                  currency={r.currency}
                                  catKinds={catKinds}
                                  matches={(q) => matches(q, r)}
                                  onPick={(c) => pickCategory(r, c)}
                                  current={r.category}
                                  catalog={catalog}
                                  onCreate={(path, kind) => create(r, path, kind)}
                                  onCancel={() => setPicker(null)}
                                />
                              )
                            ) : (
                              <div className="fix-pick">
                                {r.suggested && r.suggested !== "transfer" && (
                                  <div className="fix-suggest">
                                    <Btn
                                      primary
                                      onClick={() => decide(r, { kind: "set", category: r.suggested as string })}
                                    >
                                      {`Use ${r.suggested}`}
                                    </Btn>
                                    {!r.story && r.why && <span className="muted">{r.why}</span>}
                                  </div>
                                )}
                                <Btn
                                  primary={!r.suggested && !r.group.startsWith("outlier") && !moveMate(r)}
                                  onClick={() => openPicker(r)}
                                  label="Pick a category"
                                >
                                  Pick a category
                                </Btn>
                                {r.group === "refund-in-income" && (
                                  <Btn onClick={() => decide(r, { kind: "leave", reason: "not a refund" })}>
                                    Not a refund
                                  </Btn>
                                )}
                                {r.group.startsWith("outlier") && (
                                  <Btn
                                    primary={r.story?.before_counts[0]?.category === r.category}
                                    onClick={() => decide(r, { kind: "leave", reason: "this is real" })}
                                  >
                                    This is real
                                  </Btn>
                                )}
                                {(() => {
                                  const mate = moveMate(r);
                                  return mate ? (
                                    <>
                                      <Btn
                                        primary
                                        onClick={() => linkRow(r, mate)}
                                        label={`It is a transfer: link with ${mate.account}, ${dateLabel(mate.day)}, ${money(mate.cents, mate.currency)}`}
                                      >
                                        Link with {mate.account}
                                      </Btn>
                                      <Btn onClick={() => openPicker(r, true)}>Other transfer options</Btn>
                                      <span className="muted fix-detail">
                                        {`Links this row with ${mate.account}, ${dateLabel(mate.day)}. MoneyWiz changes when you apply.`}
                                        {mate.category &&
                                          ` That row's category (${mate.category}) goes: a transfer has none.`}
                                        {r.category && ` This row's category (${r.category}) goes too.`}
                                      </span>
                                    </>
                                  ) : (
                                    <Btn onClick={() => openPicker(r, true)} label="It is a transfer">
                                      It is a transfer
                                    </Btn>
                                  );
                                })()}
                                {r.group.startsWith("outlier") ? null : (
                                  <Btn onClick={() => decide(r, { kind: "leave", reason: "leave as is" })}>
                                    Leave as is
                                  </Btn>
                                )}
                                {r.group === "refund-in-income" && (
                                  <span className="muted">
                                    “Leave as is” keeps it counting as income. Your spending stays the same.
                                  </span>
                                )}
                              </div>
                            )}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </TableWrap>
            )}
          </fieldset>
        )}
        {!cards && moreLeft > 0 && !review && (
          <Btn
            onClick={() => setLimit((l) => l + PAGE)}
          >{`Show ${Math.min(PAGE, moreLeft)} more (${moreLeft} left)`}</Btn>
        )}

        {(group === "off-net-worth" || (!group && offAccounts.length > 0)) && (
          <div className="panel cat-panel">
            <h3>Accounts MoneyWiz leaves out of net worth</h3>
            {offAccounts.length === 0 ? (
              <p className="muted">No account needs a decision.</p>
            ) : (
              <TableWrap>
                <table aria-label="Accounts left out of net worth">
                  <thead>
                    <tr>
                      <th scope="col">Account</th>
                      <th scope="col">Kind</th>
                      <th scope="col" className="num">
                        Rows
                      </th>
                      <th scope="col">Your pick</th>
                    </tr>
                  </thead>
                  <tbody>
                    {offAccounts.map((a) => {
                      const p = accountPicks[a.account];
                      return (
                        <tr key={a.account} className={p ? "fix-done" : ""}>
                          <td>{a.account}</td>
                          <td>{a.kind}</td>
                          <td className="num">{a.rows}</td>
                          <td>
                            {p ? (
                              <div className="fix-pick">
                                <span className="chip cat-ok">
                                  {p === "count"
                                    ? `Count this account in net worth (${a.rows} rows)`
                                    : p === "remove"
                                      ? `Removed from totals (${a.rows} rows)`
                                      : "Stop asking, keep its rows"}
                                </span>
                                <Btn onClick={() => pickAccount(a.account, null)} label="Undo account pick">
                                  Undo
                                </Btn>
                              </div>
                            ) : (
                              <div className="fix-pick">
                                <Btn onClick={() => pickAccount(a.account, "count")}>
                                  {`Count this account (${a.rows} rows)`}
                                </Btn>
                                <Btn onClick={() => pickAccount(a.account, "leave")}>
                                  {`Stop asking, keep its rows (${a.rows} rows)`}
                                </Btn>
                                <Btn
                                  onClick={() => setRemoving(a.account)}
                                >{`Remove from totals (${a.rows} rows)`}</Btn>
                              </div>
                            )}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
                <p className="muted">
                  These rows already count in earned and spent. “Count this account” adds it to net worth. “Remove from
                  totals” excludes its rows from earnings and spending in Cashcast. &quot;Stop asking, keep its
                  rows&quot; changes nothing in MoneyWiz and keeps your totals.
                </p>
                {removing && (
                  <ConfirmDialog
                    label="confirm remove"
                    confirmLabel="Yes, remove it"
                    onConfirm={() => {
                      pickAccount(removing, "remove");
                      setRemoving("");
                    }}
                    onCancel={() => setRemoving("")}
                  >
                    <p>
                      Remove {removing} from your totals?{" "}
                      {`${offAccounts.find((x) => x.account === removing)?.rows ?? 0} rows stop counting in earned and spent, in every year.`}{" "}
                      Nothing changes in MoneyWiz. You can take this pick back before you save.
                    </p>
                  </ConfirmDialog>
                )}
              </TableWrap>
            )}
          </div>
        )}

        {gifts.length > 0 && (
          <section className="panel cat-panel">
            <h3>Gifts received for investing</h3>
            <p className="muted">Recorded separately. These deposits do not count as pay or settle a withdrawal.</p>
            <ul className="cat-list" aria-label="Gifts received for investing">
              {gifts.map((gift) => (
                <li key={`${gift.account}|${gift.day}|${gift.cents}`}>
                  {dateLabel(gift.day)} · {gift.account} · <strong>{money(gift.cents, gift.currency)}</strong>
                </li>
              ))}
            </ul>
          </section>
        )}

        {(group === TRANSFERS || (!group && shownTransfers > 0)) && (
          <div className="panel cat-panel">
            <h3>Transfers to check</h3>
            {tError && <p role="alert">{tError}</p>}
            <LoadLine
              read={tRead}
              what="Reading your transfer groups"
              failed="Could not read the transfer groups."
              minHeight="10rem"
            />
            <TransferCards
              state={transfers}
              busy={tBusy}
              onLeave={(p) => settleTransfer(p, false)}
              onUndo={(p) => settleTransfer(p, true)}
              links={cardLinks}
              linkRefused={cardRefused}
              onLink={linkFromCard}
              onUnlink={unlinkFromCard}
            />
          </div>
        )}

        {explained.length > 0 && (
          <fieldset className="panel cat-panel" aria-label="Settled by the rules">
            <h3>Settled by the rules ({explained.reduce((n, g) => n + g.count, 0)})</h3>
            <ul className="cat-list">
              {explained.map((g) => (
                <li key={g.word}>
                  {g.title}: {g.count} {g.count === 1 ? "row" : "rows"}. {g.note}
                </li>
              ))}
            </ul>
          </fieldset>
        )}

        <YourDecisions
          rows={data.settled ?? []}
          accounts={data.decided_accounts ?? []}
          missing={data.decided_missing ?? 0}
          onForget={forgetDecision}
        />
      </fieldset>
      {(cards || doneAll > 0 || error || result || busy) && (
        <div className={doneAll || error || result || busy ? "fixcard-bar fix-batch" : "correction-count"} ref={batch}>
          {result?.exit !== 0 && (
            <output aria-label="batch count">
              {doneAll} decided, {left} left
            </output>
          )}
          {busy === "preview" && (
            <output className="fix-batch-status">Preparing your preview… MoneyWiz is unchanged.</output>
          )}
          {busy === "apply" && (
            <output className="fix-batch-status">
              {retry || !changes ? "Saving your decisions…" : "Backing up, applying and verifying changes…"} Keep this
              page open.
            </output>
          )}
          {error && (
            <p className="fix-batch-error" role="alert">
              <strong>
                {retry ? "MoneyWiz verified the changes. Cashcast could not save your decisions." : "Review paused."}
              </strong>{" "}
              {error}
            </p>
          )}
          {retry && (
            <Btn primary onClick={doApply} busy={busy === "apply"}>
              Retry saving decisions
            </Btn>
          )}
          {doneAll > 0 && preview === null && !retry && (
            <Btn primary onClick={finish} busy={busy === "preview"}>
              Preview changes
            </Btn>
          )}
          {doneAll > 0 && !retry && (
            <div className="fix-batch-review">
              {!busy && preview !== null && (
                <output className="fix-batch-status">Preview ready. Nothing has changed in MoneyWiz.</output>
              )}
              <ul className="cat-list" aria-label="batch summary">
                {catEdits > 0 && (
                  <li>{catEdits === 1 ? "1 row changes" : `${catEdits} rows change`} category in MoneyWiz.</li>
                )}
                {linkCount > 0 && (
                  <li>
                    {linkCount === 1 ? "1 transfer link joins" : `${linkCount} transfer links join`} two rows
                    {linkCount === 1 ? "" : " each"} into one transfer.
                  </li>
                )}
                {deleteCount > 0 && (
                  <li>
                    <strong>
                      {deleteCount === 1 ? "1 row is deleted" : `${deleteCount} rows are deleted`} from MoneyWiz.
                    </strong>
                  </li>
                )}
                {moveCount > 0 && (
                  <li>
                    {moveCount === 1 ? "1 wrong transfer link moves" : `${moveCount} wrong transfer links move`}. Each
                    one removes the false row in the other account.
                  </li>
                )}
                {countAccounts.length > 0 && (
                  <li>
                    {countAccounts.length} {countAccounts.length === 1 ? "account is" : "accounts are"} counted in net
                    worth in MoneyWiz.
                  </li>
                )}
                {accepted.length + leaveAccounts.length > 0 && (
                  <li>
                    {accepted.length + leaveAccounts.length} decisions are remembered and do not come back. MoneyWiz is
                    not changed for them.
                  </li>
                )}
                {removeAccounts.length > 0 && (
                  <li>
                    {removeAccounts.length} {removeAccounts.length === 1 ? "account is" : "accounts are"} removed from
                    your totals. MoneyWiz is not changed for {removeAccounts.length === 1 ? "it" : "them"}.
                  </li>
                )}
              </ul>
              {preview !== null && changes === 0 && (
                <div className="cat-buttons">
                  <Btn primary onClick={doApply} busy={busy === "apply"}>
                    Save decisions
                  </Btn>
                </div>
              )}
              {preview !== null && changes > 0 && (
                <ConfirmDialog
                  label="confirm apply"
                  confirmLabel="Back up and apply"
                  busy={busy === "apply"}
                  onConfirm={doApply}
                  onCancel={() => {
                    setPreview(null);
                    void clearStaged();
                  }}
                >
                  <p>Review your MoneyWiz changes</p>
                  {[...new Set(edits.filter((e) => e.create_category).map((e) => e.category))].map((path) => (
                    <p key={path}>New category · {path}</p>
                  ))}
                  <ul className="cat-list">
                    {summarize(edits).map((l) => (
                      <li key={l}>{l}</li>
                    ))}
                    {countAccounts.length > 0 && (
                      <li>
                        {countAccounts.length} {countAccounts.length === 1 ? "account" : "accounts"} counted in net
                        worth
                      </li>
                    )}
                  </ul>
                  <p>
                    Cashcast makes a backup and tests the changes on a copy. MoneyWiz closes for the update and reopens
                    afterward. Cashcast then checks the changes.
                  </p>
                </ConfirmDialog>
              )}
              {preview !== null && (
                <details>
                  <summary>Preview details</summary>
                  <pre className="action-output" aria-label="preview">
                    {preview}
                  </pre>
                </details>
              )}
            </div>
          )}

          {result && (
            <div className="fix-batch-review" aria-label="result">
              {result.exit === 0 ? (
                <output className="fix-batch-status">
                  <strong>{result.output.match(VERIFIED) ? "Changes verified and saved." : result.output}</strong>{" "}
                  {result.output.match(VERIFIED)?.[0]}
                </output>
              ) : (
                <p className="fix-batch-error" role="alert">
                  Could not verify every change. Check MoneyWiz before trying again. {result.output}
                </p>
              )}
              {result.output.match(BACKUP) && (
                <p>
                  Undo: the backup is in <code>{result.output.match(BACKUP)?.[1]?.trim()}</code>. Quit MoneyWiz and
                  restore it as step 8 of the <code>edit-in-place</code> playbook says.
                </p>
              )}
            </div>
          )}
        </div>
      )}
      {!doneAll && !busy && !tBusy && !acceptOpen && !picker && !removing && (
        <a className="route-link" href="#/categories">
          Manage category names
        </a>
      )}
    </section>
  );
}
