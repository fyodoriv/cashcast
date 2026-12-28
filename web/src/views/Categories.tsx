import { useEffect, useMemo, useRef, useState } from "react";
import "./corrections.css";
import { LoadLine, useRead } from "../LoadStatus";
import { TableWrap } from "../TableWrap";
import { fetchCategories, runAction } from "../api";
import { dateLabel } from "../format";
import type {
  ActionResult,
  CategoryEvidence,
  CategoryOp,
  CategoryOrigin,
  MoneyWizCategories,
  MoneyWizCategory,
} from "../types";

export interface CategoriesApi {
  load: (user: string, signal?: AbortSignal) => Promise<MoneyWizCategories>;
  run: (
    user: string,
    name: string,
    values: Record<string, string | boolean>,
    confirm: boolean,
  ) => Promise<ActionResult>;
}

const realApi: CategoriesApi = { load: fetchCategories, run: runAction };

type Mode = "keep" | "rename" | "merge" | "map";
export interface Pick {
  mode: Mode;
  value: string;
}

const parent = (path: string) => path.split("/").slice(0, -1).join("/");
const leaf = (path: string) => path.split("/").pop() ?? path;

/** The migration ops for what the owner picked: adds first, then renames and suggestions, then merges. */
export function buildOps(
  data: MoneyWizCategories,
  picks: Record<string, Pick>,
  adds: string[],
  accepted: number[],
): CategoryOp[] {
  const first: CategoryOp[] = [];
  const middle: CategoryOp[] = [];
  const last: CategoryOp[] = [];
  const added = new Set<string>();
  const add = (path: string, kind: string) => {
    if (added.has(path) || data.categories.some((c) => c.path === path)) return;
    added.add(path);
    first.push(path.includes("/") ? { add: path } : { add: path, kind: kind === "income" ? "income" : "expense" });
  };
  for (const path of adds) add(path, "expense");
  for (const c of data.categories) {
    const p = picks[c.path];
    const value = p?.value.trim() ?? "";
    if (!p || p.mode === "keep" || !value) continue;
    if (p.mode === "rename") middle.push({ rename: c.path, to: value });
    else if (p.mode === "merge") last.push({ delete: c.path, move_to: value });
    else if (parent(value) === parent(c.path)) middle.push({ rename: c.path, to: leaf(value) });
    else {
      add(value, c.kind);
      last.push({ delete: c.path, move_to: value });
    }
  }
  for (const i of accepted) {
    for (const op of data.suggestions[i]?.ops ?? []) {
      if (op.add) add(op.add, op.kind ?? "expense");
      else (op.delete ? last : middle).push(op);
    }
  }
  return [...first, ...middle, ...last];
}

/** One op in plain words. */
export function describe(op: CategoryOp): string {
  if (op.add) return `Add "${op.add}"`;
  if (op.rename) return `Rename "${op.rename}" to "${op.to}"`;
  if (op.move && op.only)
    return `Move only ${op.only === "income" ? "positive" : "negative"} amounts from "${op.move}" to "${op.to}"`;
  if (op.move) return `Move the rows of "${op.move}" to "${op.to}"`;
  if (op.delete && op.move_to) return `Merge "${op.delete}" into "${op.move_to}" (its rows move)`;
  return `Delete "${op.delete}" (it has no rows)`;
}

function status(c: MoneyWizCategory): { label: string; tone: string } {
  if (c.shared) return { label: "Two share this name", tone: "warn" };
  if (c.cashcast) return { label: "Matches", tone: "ok" };
  if (c.suggested.length) return { label: "Suggestion", tone: "accent" };
  return { label: "Not used by cashcast", tone: "muted" };
}

const BACKUP = /Backup of the database before the change: (.+)/;

// Keep only decisions about unchanged issues in this browser, separately for each person.
const storageKey = (user: string) => `cashcast-category-keep:${user}`;
const loadKept = (user: string): string[] => {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(storageKey(user)) ?? "[]");
    if (Array.isArray(stored)) return stored.filter((k) => typeof k === "string");
  } catch {
    // Storage may be disabled. Review still works for this visit.
  }
  return [];
};
type Issue = {
  optional?: boolean;
  title: string;
  details: string;
  proposed: CategoryOp[];
  category?: MoneyWizCategory;
};
type Answer = "keep" | "skip" | CategoryOp[];
// Extra display details do not invalidate a draft from the same tree.
const signature = (q: Issue) =>
  JSON.stringify([
    q.title,
    q.details,
    q.proposed,
    q.category?.variants?.map(({ childNames: _names, totalRows: _total, ...identity }) => identity),
  ]);

function issues(data: MoneyWizCategories) {
  const list: Issue[] = [];
  const covered = new Set<string>();
  const duplicates = data.categories.filter((c) => (c.variants?.length ?? 0) > 1);
  const shared = (path: string) => duplicates.some((c) => path === c.path || path.startsWith(`${c.path}/`));
  for (const c of duplicates) {
    if (duplicates.some((other) => c.path.startsWith(`${other.path}/`))) continue;
    list.push({
      title: `Which “${c.path}” should have a new name?`,
      details:
        "Keeping them separate leaves both names unchanged. Renaming one also updates the paths of its subcategories.",
      proposed: [],
      category: c,
    });
  }
  for (const { reason, ops } of data.suggestions) {
    if (!ops.length) continue;
    const paths = ops.flatMap((op) => [op.rename, op.add, op.move, op.delete].filter((p): p is string => !!p));
    if (paths.some(shared)) continue;
    for (const p of paths) covered.add(p);
    list.push({ title: `${describe(ops.at(-1) as CategoryOp)}?`, details: reason, proposed: ops });
  }
  for (const path of data.missing) {
    if (covered.has(path) || shared(path)) continue;
    list.push({
      title: `Add “${path}”?`,
      details: "Cashcast uses this category. It is missing from MoneyWiz.",
      proposed: [{ add: path }],
    });
  }
  for (const c of data.categories) {
    if (c.shared || shared(c.path) || c.cashcast || covered.has(c.path)) continue;
    const links = data.suggestions
      .find((s) => !s.ops.length && s.reason.startsWith(`"${c.path}"`))
      ?.reason.split(". ")[0];
    list.push({
      optional: !links,
      title: `Keep “${c.path}” or give it a new name?`,
      details:
        links ??
        `Cashcast has no matching name. This ${c.kind} category has ${c.rows} transactions and ${c.subcategories} subcategories.`,
      proposed: [],
      category: c,
    });
  }
  return list;
}

type Variant = NonNullable<MoneyWizCategory["variants"]>[number];
function variantLabel(v: Variant, variants: Variant[]) {
  const type = v.kind === "expense" ? "Money you spend" : v.kind === "income" ? "Money you receive" : "Category";
  const matching = variants.filter((other) => other.kind === v.kind);
  return matching.length > 1 ? `${type} · ${matching.indexOf(v) + 1} of ${matching.length}` : type;
}
function usage(v: Variant) {
  const n = v.totalRows ?? v.rows;
  const count = `${n} ${n === 1 ? "transaction" : "transactions"}`;
  if (!v.subcategories) return count;
  const children = `${v.subcategories} ${v.subcategories === 1 ? "subcategory" : "subcategories"}`;
  return v.totalRows === undefined
    ? `${count} here · ${children}`
    : `${count} including ${v.totalRows - v.rows} in ${children}`;
}
function lessUsed(variants: Variant[]) {
  if (variants.some((v) => v.subcategories > 0 && v.totalRows === undefined)) return undefined;
  const min = Math.min(...variants.map((v) => v.totalRows ?? v.rows));
  const fewest = variants.filter((v) => (v.totalRows ?? v.rows) === min);
  return fewest.length === 1 ? fewest[0] : undefined;
}
function renameLabel(path: string, name: string) {
  return `${path} → ${[parent(path), name].filter(Boolean).join("/")}`;
}
function describeSelection(op: CategoryOp, data: MoneyWizCategories) {
  const variants = data.categories.find((c) => c.path === op.rename)?.variants;
  const variant = variants?.find((v) => v.id === op.source_id);
  return variant && variants && op.rename && op.to
    ? `${variantLabel(variant, variants)} · ${usage(variant)}. ${renameLabel(op.rename, op.to)}`
    : describe(op);
}

const signedAmount = new Intl.NumberFormat("en-CA", {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
  signDisplay: "exceptZero",
});
const transactionPageSize = 20;

/** Read only from the current owner's response. Only the page offset is component state. */
function CategoryTransactions({ label, rows, empty }: { label: string; rows?: CategoryEvidence[]; empty?: boolean }) {
  const [offset, setOffset] = useState<number | null>(null);
  const panel = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const newest = useMemo(() => rows?.slice().sort((a, b) => b.date.localeCompare(a.date)) ?? [], [rows]);
  const count = newest.length;
  if (!count)
    return (
      <p className="muted category-no-examples">
        {empty ? "No primary transactions here. Check smaller splits separately." : "Transaction details unavailable."}
      </p>
    );
  const start = offset ?? 0;
  const end = Math.min(count, start + (offset === null ? 3 : transactionPageSize));
  const page = (next: number | null) => {
    setOffset(next);
    if (list.current) list.current.scrollTop = 0;
    panel.current?.scrollIntoView?.({ block: "start" });
  };
  return (
    <div className="category-transactions" ref={panel}>
      <div className="category-transaction-count">
        {offset === null
          ? count > 3
            ? "Latest 3 transactions"
            : count === 1
              ? "Transaction"
              : "Transactions"
          : `${start + 1}–${end} of ${count}`}
      </div>
      <ul
        ref={list}
        className={offset === null ? undefined : "category-full-page"}
        aria-label={`Transactions for ${label}`}
      >
        {newest.slice(start, end).map((r, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: stateless rows may be identical and contain no transaction identifiers.
          <li key={start + index}>
            <div className="category-transaction-line">
              <time dateTime={r.date}>{r.date ? dateLabel(r.date) : "Unknown date"}</time>
              <strong>
                {signedAmount.format(r.cents / 100)} {r.currency || "Unknown currency"}
              </strong>
            </div>
            <div>{r.description.trim() || "Merchant unavailable"}</div>
            <div className="muted">
              {r.account.trim() || "Unknown account"} · {r.path || label}
            </div>
            {r.split && (
              <div className="category-split">
                Split across categories. Amount shown is the whole transaction total.
              </div>
            )}
          </li>
        ))}
      </ul>
      {count > 3 && (
        <div className="category-transaction-buttons">
          {offset === null ? (
            <button type="button" className="cat-btn" onClick={() => page(0)}>
              {count <= transactionPageSize ? `Show all ${count} transactions` : `Browse ${count} transactions`}
            </button>
          ) : (
            <>
              {start > 0 && (
                <button type="button" className="cat-btn" onClick={() => page(start - transactionPageSize)}>
                  Previous 20
                </button>
              )}
              {end < count && (
                <button type="button" className="cat-btn" onClick={() => page(end)}>
                  Next {Math.min(count - end, transactionPageSize)}
                </button>
              )}
              <button type="button" className="cat-btn" onClick={() => page(null)}>
                Show latest 3
              </button>
            </>
          )}
        </div>
      )}
    </div>
  );
}
const moveCaution =
  "This uses the amount’s sign. A positive amount can be a refund. Check the transactions before changing their category.";
function affectsSplit(data: MoneyWizCategories, ops: CategoryOp[]) {
  return ops.some((op) => {
    const path = op.move ?? (op.move_to ? op.delete : undefined);
    if (!path) return false;
    const key = `path:${path}`;
    return (data.origins?.[key]?.splits ?? 0) > 0 || data.transactions?.[key]?.some((r) => r.split);
  });
}
function OriginNote({ info }: { info?: CategoryOrigin }) {
  if (!info) return null;
  const status =
    info.status === "cashcast"
      ? "Created by Cashcast"
      : info.status === "likely"
        ? "Possible Cashcast addition"
        : "Creator unknown";
  return (
    <div className="category-origin">
      <strong>{status}</strong>
      <div>{info.reason}</div>
      {info.rows > 0 && (
        <div className="muted">
          Cashcast imported {info.imported} of {info.rows} {info.rows === 1 ? "transaction" : "transactions"} now in
          this category or its subcategories.
        </div>
      )}
      {info.splits > 0 && (
        <div>
          {info.splits} {info.splits === 1 ? "transaction is" : "transactions are"} split across categories.
        </div>
      )}
      {info.suggestedFix && <div>{info.suggestedFix}</div>}
    </div>
  );
}
function OriginHistory({ origins, busy }: { origins: Record<string, CategoryOrigin>; busy: boolean }) {
  const priority = { cashcast: 0, likely: 1, unknown: 2 };
  const entries = Object.entries(origins).sort(
    ([, a], [, b]) => priority[a.status] - priority[b.status] || a.path.localeCompare(b.path),
  );
  if (!entries.length) return null;
  const confirmed = entries.filter(([, o]) => o.status === "cashcast").length;
  const possible = entries.filter(([, o]) => o.status === "likely").length;
  return (
    <details className="category-table origin-history">
      <summary>
        Category creation history · {confirmed} confirmed, {possible} possible, {entries.length - confirmed - possible}{" "}
        unknown
      </summary>
      <p>
        Importing transactions into a category does not prove who created it. Renaming a category leaves every
        transaction in place.
      </p>
      {!busy && (
        <a className="route-link" href="#/fixcategories">
          Review these transactions in Fix categories
        </a>
      )}
      <ul aria-label="Category creation evidence">
        {entries.map(([key, info]) => (
          <li key={key}>
            <strong>
              {info.path} ·{" "}
              {info.kind === "income"
                ? "Money you receive"
                : info.kind === "expense"
                  ? "Money you spend"
                  : "Unknown type"}
            </strong>
            <OriginNote info={info} />
          </li>
        ))}
      </ul>
    </details>
  );
}
function CategoryChoice({
  issue,
  data,
  previous,
  choose,
}: { issue: Issue; data: MoneyWizCategories; previous?: Answer; choose: (value: Answer) => void }) {
  const c = issue.category;
  const variants = c?.variants ?? [];
  const old = Array.isArray(previous) ? previous[0] : undefined;
  const suggested = lessUsed(variants);
  const [source, setSource] = useState(old?.source_id ?? suggested?.id);
  const [name, setName] = useState(old?.to);
  if (!c) {
    const op = issue.proposed.at(-1);
    const sources = new Set(issue.proposed.map((o) => o.move ?? o.rename ?? o.delete));
    const split = affectsSplit(data, issue.proposed);
    return (
      <>
        {issue.proposed.length > 1 && (
          <ul className="cat-list">
            {issue.proposed.map((o) => (
              <li key={describe(o)}>{describe(o)}</li>
            ))}
          </ul>
        )}
        {Array.from(sources).map((path) =>
          path ? (
            <div key={path}>
              <OriginNote info={data.origins?.[`path:${path}`]} />
              {data.transactions?.[`path:${path}`]?.length ? (
                <CategoryTransactions rows={data.transactions[`path:${path}`]} label={path} />
              ) : null}
            </div>
          ) : null,
        )}
        <div className="cat-buttons">
          {split ? (
            <p>
              Split transactions need individual review. <a href="#/fixcategories">Open Fix categories</a>
            </p>
          ) : (
            <button className="cat-btn primary" type="button" onClick={() => choose(issue.proposed)}>
              {op?.add
                ? "Add category"
                : op?.move_to
                  ? "Merge categories"
                  : op?.delete
                    ? "Remove empty category"
                    : op?.move
                      ? "Move transactions"
                      : "Use suggestion"}
            </button>
          )}
          <button className="cat-btn" type="button" onClick={() => choose("keep")}>
            Keep as is
          </button>
        </div>
      </>
    );
  }
  const variant = variants.find((v) => v.id === source);
  const used = (value: string) =>
    data.categories.some(
      (other) => parent(c.path) === parent(other.path) && leaf(other.path).toLowerCase() === value.toLowerCase(),
    );
  const matching = variants.filter((v) => v.kind === variant?.kind);
  const direction = variant?.kind === "expense" ? "money out" : variant?.kind === "income" ? "money in" : "category";
  const number = variant && matching.length > 1 ? ` ${matching.indexOf(variant) + 1}` : "";
  const base = `${leaf(c.path)} (${direction}${number})`;
  let suggestion = base;
  for (let n = 2; used(suggestion); n++) suggestion = `${base} ${n}`;
  const text = name ?? (variant ? suggestion : "");
  const valid = !!text.trim() && !text.includes("/") && !used(text.trim());
  return (
    <>
      {variants.length > 1 && (
        <fieldset className="category-variants">
          <legend>Which one should get a new name?</legend>
          <div className="variant-options">
            {variants.map((v) => (
              <div className="variant-option" key={v.id}>
                <label>
                  <input
                    type="radio"
                    name="rename-variant"
                    checked={source === v.id}
                    onChange={() => {
                      setSource(v.id);
                      setName(undefined);
                    }}
                  />
                  <span>
                    <strong>{variantLabel(v, variants)}</strong>
                    <span>{usage(v)}</span>
                    {v.childNames?.length ? <span>Includes {v.childNames.slice(0, 3).join(", ")}</span> : null}
                    {v === suggested && <span className="variant-suggestion">Suggested · fewer transactions</span>}
                  </span>
                </label>
                <OriginNote info={data.origins?.[v.id]} />
                <CategoryTransactions
                  label={variantLabel(v, variants)}
                  rows={data.transactions?.[v.id]}
                  empty={(v.totalRows ?? (v.subcategories ? undefined : v.rows)) === 0}
                />
              </div>
            ))}
          </div>
        </fieldset>
      )}
      {!variants.length && <OriginNote info={data.origins?.[`path:${c.path}`]} />}
      {!variants.length && data.transactions?.[`path:${c.path}`]?.length ? (
        <CategoryTransactions rows={data.transactions[`path:${c.path}`]} label={c.path} />
      ) : null}
      {(!variants.length || variant) && (
        <label>
          New name
          <input value={text} onChange={(e) => setName(e.target.value)} />
        </label>
      )}
      {text && !valid && <p className="correction-risk">Choose an unused name without a slash.</p>}
      {variant && valid && <p className="rename-preview">{renameLabel(c.path, text.trim())}</p>}
      {variants.length > 1 && (
        <p className="rename-scope">
          Only the selected name changes.{" "}
          {variants.length === 2 ? "The other name stays the same." : "The other names stay the same."} No money moves
          and no transactions are deleted.
        </p>
      )}
      <div className="cat-buttons">
        <button
          type="button"
          className="cat-btn primary"
          disabled={!valid || (!!variants.length && !variant)}
          onClick={() => choose([{ rename: c.path, to: text.trim(), ...(variant ? { source_id: variant.id } : {}) }])}
        >
          {variants.length > 1 ? `Rename “${c.path}”` : "Use new name"}
        </button>
        <button type="button" className="cat-btn" onClick={() => choose("keep")}>
          {variants.length === 2 ? "Keep both names" : variants.length > 2 ? "Keep all names" : "Keep name"}
        </button>
      </div>
    </>
  );
}

// Show only the counts and checks. Raw output also names internal files and fingerprints.
function previewSummary(output: string, ops: CategoryOp[]) {
  const changes = [
    ["addition", ops.filter((o) => o.add).length],
    ["rename", ops.filter((o) => o.rename).length],
    ["move", ops.filter((o) => o.move).length],
    ["removal", ops.filter((o) => o.delete).length],
  ] as const;
  const lines = changes.filter(([, n]) => n > 0).map(([label, n]) => `${n} ${label}${n === 1 ? "" : "s"}`);
  const rows = output.match(/(\d+) rows change category\b/)?.[1];
  if (rows) lines.push(`${rows} ${rows === "1" ? "transaction changes" : "transactions change"} category`);
  if (/^Rollback computed and checked:/m.test(output)) lines.push("Undo checked");
  return lines.join(" · ");
}

const humanError = (message: string) => {
  if (/changed since|plan changed/i.test(message))
    return "The saved plan no longer matches your categories. Reload the list and review the current choices.";
  if (/\.toml|bin\/cashcast|--(?:ops|yes)|migration file/i.test(message))
    return "The saved plan could not be checked. Reload the list to review it before starting another plan.";
  return message || "Cashcast could not complete this step. Check your choices and try again.";
};

/** MoneyWiz categories beside cashcast's: pick changes, preview the plan, apply with a backup, undo. */
export function Categories({
  user,
  api = realApi,
  onChanged,
}: { user: string; api?: CategoriesApi; onChanged?: () => void }) {
  const read = useRead(`categories|${user}`, (signal) => api.load(user, signal), {
    route: "/api/moneywiz-categories",
  });
  const data = read.data;
  const line = (
    <LoadLine
      read={read}
      what="Reading your MoneyWiz categories"
      failed="Could not read your MoneyWiz categories."
      minHeight="14rem"
    />
  );
  if (!data) {
    return (
      <section>
        <h2>Categories in MoneyWiz</h2>
        {line}
      </section>
    );
  }
  if (data.error) {
    return (
      <section>
        <h2>Categories in MoneyWiz</h2>
        <p role="alert">Could not read category names. {humanError(data.error)}</p>
        <button className="cat-btn" type="button" onClick={read.reload}>
          Reload categories
        </button>
      </section>
    );
  }

  return <CategoryReview key={user} user={user} read={read} data={data} api={api} line={line} onChanged={onChanged} />;
}
// Drafts live in this tab for one person. An applied batch or a changed tree discards the draft.
// A restored draft can never restore a preview or authorize a write.
const draftKey = (user: string) => `cashcast-category-draft:${user}`;
type Draft = { scope: string; picks: Record<string, Pick>; adds: string[]; answers: [number, CategoryOp[]][] };
function readDraft(user: string, scope: string, questions: Issue[]) {
  try {
    const raw = sessionStorage.getItem(draftKey(user));
    if (!raw) return;
    const draft: Draft = JSON.parse(raw);
    if (draft.scope !== scope || !draft.picks || !Array.isArray(draft.adds) || !Array.isArray(draft.answers)) return;
    const answers: Record<string, Answer> = {};
    for (const [index, ops] of draft.answers) {
      const q = questions[index];
      if (!q || !Array.isArray(ops) || !ops.length) return;
      const c = q.category;
      if (c) {
        const op = ops[0];
        const source = c.variants?.length ? c.variants.find((v) => v.id === op.source_id) : undefined;
        if (ops.length !== 1 || op.rename !== c.path || !op.to?.trim() || (c.shared && !source)) return;
        answers[signature(q)] = [{ rename: c.path, to: op.to, ...(source ? { source_id: source.id } : {}) }];
      } else if (JSON.stringify(ops) === JSON.stringify(q.proposed)) answers[signature(q)] = q.proposed;
      else return;
    }
    if (
      Object.values(draft.picks).some(
        (p) => !p || typeof p.value !== "string" || !["keep", "merge", "map", "rename"].includes(p.mode),
      ) ||
      draft.adds.some((a) => typeof a !== "string")
    )
      return;
    return { answers, adds: draft.adds, picks: draft.picks };
  } catch {
    return;
  }
}
function CategoryReview({
  user,
  read,
  data,
  api,
  line,
  onChanged,
}: {
  user: string;
  read: { refreshing: boolean; reload: () => void };
  data: MoneyWizCategories;
  api: CategoriesApi;
  line: React.ReactNode;
  onChanged?: () => void;
}) {
  const [error, setError] = useState("");
  const [done, setDone] = useState("");
  const all = issues(data);
  const scope = JSON.stringify([data.tree, all.map(signature)]);
  const [restored] = useState(() => readDraft(user, scope, all));
  const [picks, setPicks] = useState<Record<string, Pick>>(restored?.picks ?? {});
  const [adds, setAdds] = useState<string[]>(restored?.adds ?? []);
  const [answers, setAnswers] = useState<Record<string, Answer>>(restored?.answers ?? {});
  const [kept, setKept] = useState(() => loadKept(user));
  const [optional, setOptional] = useState(false);
  const available = all.filter((q) => !kept.includes(signature(q)));
  const queue = (other: boolean) => available.filter((q) => !!q.optional === other);
  const questions = queue(optional);
  const firstOpen = (list: Issue[]) => {
    const open = list.findIndex((q) => !answers[signature(q)]);
    return open < 0 ? list.length : open;
  };
  const [cursor, setCursor] = useState(() => firstOpen(questions));
  const [replace, setReplace] = useState(false);
  const [staged, setStaged] = useState("");
  const [preview, setPreview] = useState<ActionResult | null>(null);
  const [backup, setBackup] = useState<string | null>(null);
  const [confirming, setConfirming] = useState<"undo" | null>(null);
  const [phase, setPhase] = useState("");
  const plan = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (phase || preview || error || done) plan.current?.scrollIntoView?.({ block: "center" });
  }, [phase, preview, error, done]);
  const busy = !!phase || read.refreshing;
  const waiting = data.pending.length > 0;
  const generated = !staged && data.pending.length === 1 && data.pending[0].endsWith("-suggested.toml");
  const webDraft = data.pending.length === 1 && data.pending[0].endsWith("-web.toml");
  const saved = waiting && !generated && !replace && !staged;
  useEffect(() => {
    const selected: Draft["answers"] = [];
    for (const [index, question] of issues(data).entries()) {
      const value = answers[signature(question)];
      if (Array.isArray(value)) selected.push([index, value]);
    }
    try {
      if (selected.length || adds.length || Object.keys(picks).length) {
        sessionStorage.setItem(draftKey(user), JSON.stringify({ scope, picks, adds, answers: selected }));
      } else sessionStorage.removeItem(draftKey(user));
    } catch {
      setError("Your browser could not keep this draft. Finish your review before leaving this page.");
    }
  }, [user, data, scope, picks, adds, answers]);
  const issue = questions[cursor];
  const chosen = available.flatMap((q) => {
    const answer = answers[signature(q)];
    return Array.isArray(answer) ? answer : [];
  });
  const skipped = questions.filter((q) => answers[signature(q)] === "skip").length;
  const ownPlan = buildOps({ ...data, suggestions: [{ reason: "", ops: chosen }] }, picks, adds, [0]);
  const ops = saved ? (data.pendingOps ?? []) : ownPlan;
  const blocked = affectsSplit(data, ops);
  const unchanged = all.filter(
    (q) => q.optional && !ownPlan.some((op) => op.rename === q.category?.path || op.delete === q.category?.path),
  ).length;
  const reset = () => {
    setPreview(null);
    setConfirming(null);
    setError("");
    setDone("");
  };
  const pick = (path: string, p: Pick) => {
    setPicks({ ...picks, [path]: p });
    reset();
  };
  const answer = (choice: Answer) => {
    if (!issue || busy) return;
    reset();
    const key = signature(issue);
    const next = { ...answers, [key]: choice };
    setAnswers(next);
    setCursor(cursor + 1);
    try {
      const stored = loadKept(user);
      const signatures = all
        .map(signature)
        .filter((k) => next[k] === "keep" || (next[k] === undefined && stored.includes(k)));
      if (signatures.length) localStorage.setItem(storageKey(user), JSON.stringify(signatures));
      else localStorage.removeItem(storageKey(user));
    } catch {
      setError("This browser could not remember your choices. You can still finish this review.");
    }
  };
  const undoLast = () => {
    const previous = questions[cursor - 1];
    if (!previous || busy) return;
    reset();
    const key = signature(previous);
    const { [key]: _undone, ...rest } = answers;
    setAnswers(rest);
    setCursor(cursor - 1);
    try {
      const remaining = loadKept(user).filter((k) => k !== key);
      if (remaining.length) localStorage.setItem(storageKey(user), JSON.stringify(remaining));
      else localStorage.removeItem(storageKey(user));
    } catch {
      setError("Your browser could not remove the saved choice. You can still change this answer here.");
    }
  };
  const step = async (values: Record<string, string | boolean>, confirm = false) => {
    const r = await api.run(user, "moneywiz", { action: "categories", ...values }, confirm);
    if (r.exit !== 0) throw new Error(humanError(r.output.trim()));
    return r;
  };
  const guard = async (message: string, work: () => Promise<void>) => {
    if (busy) return;
    setPhase(message);
    reset();
    try {
      await work();
    } catch (e) {
      setError(humanError(e instanceof Error ? e.message : String(e)));
    } finally {
      setPhase("");
    }
  };
  const doPreview = () =>
    guard("Preparing your preview… MoneyWiz is unchanged.", async () => {
      const reviewed = JSON.stringify(ops);
      if (!saved && staged !== reviewed) {
        await step({ step: "new", name: "Picked in the web app", ops: reviewed });
        setStaged(reviewed);
        setReplace(false);
      }
      setPreview(await step({ step: "migrate", dry_run: true, ops: reviewed }));
    });
  const doApply = (which: "migrate" | "rollback") =>
    guard(
      which === "migrate" ? "Backing up, applying and checking your plan…" : "Undoing the last category change…",
      async () => {
        const r = await step(
          { step: which, yes: true, ...(which === "migrate" ? { ops: JSON.stringify(ops) } : {}) },
          true,
        );
        setDone(which === "migrate" ? "Category changes saved." : "Last category change undone.");
        setBackup(r.output.match(BACKUP)?.[1]?.trim() ?? null);
        setPicks({});
        setAdds([]);
        setAnswers({});
        setKept(loadKept(user));
        setCursor(0);
        setOptional(false);
        setReplace(false);
        setStaged("");
        read.reload();
        onChanged?.();
      },
    );

  const editing = ops.length > 0 || Object.values(picks).some((p) => p.mode !== "keep");
  const targets = (c: MoneyWizCategory) =>
    data.categories
      .filter(
        (other) =>
          !other.shared &&
          other.path !== c.path &&
          other.kind === c.kind &&
          c.kind !== "unknown" &&
          !other.path.startsWith(`${c.path}/`),
      )
      .map((other) => other.path);
  const previewLabel = saved
    ? "Preview saved plan"
    : generated
      ? "Replace suggestions and preview"
      : replace
        ? "Replace saved plan and preview"
        : "Preview plan";

  return (
    <section className="categories">
      <header className="page-head">
        <h2>Categories in MoneyWiz</h2>
        {!editing && !busy && !confirming && (
          <a className="route-link" href="#/fixcategories">
            Review transactions
          </a>
        )}
        <p className="lead">
          Review one question at a time. Preview checks the plan. MoneyWiz changes only when you confirm.
        </p>
      </header>
      {line}
      <fieldset className="fix-lock" disabled={busy}>
        {saved ? (
          <section className="panel cat-panel">
            <h3>A saved plan is waiting</h3>
            <p>
              {ops.length
                ? "Review these changes before starting another plan."
                : "This plan has no changes available to preview. Reload to check for updates."}
            </p>
            {webDraft && (
              <button
                className="cat-btn"
                type="button"
                onClick={() => {
                  reset();
                  setReplace(true);
                }}
              >
                Review new choices instead
              </button>
            )}
            {!ops.length && (
              <button type="button" className="cat-btn" onClick={read.reload}>
                Reload categories
              </button>
            )}
          </section>
        ) : (
          <>
            {generated && (
              <p className="muted">
                There is a suggested plan. Review the current questions below. Previewing replaces those suggestions
                with just your choices.
              </p>
            )}
            {replace && (
              <p className="correction-risk">
                Previewing new choices will replace your saved plan.{" "}
                <button
                  className="cat-btn"
                  type="button"
                  onClick={() => {
                    reset();
                    setReplace(false);
                  }}
                >
                  Return to saved plan
                </button>
              </p>
            )}
            {restored && !done && ownPlan.length > 0 && (
              <p className="muted">Restored your choices from this tab. Preview again before applying.</p>
            )}
            <section aria-label="Category question" className="panel cat-panel category-question">
              {issue ? (
                <>
                  <output aria-label="Question progress">
                    {optional ? "Optional name" : "Question"} {cursor + 1} of {questions.length}
                  </output>
                  {issue.category?.variants && issue.category.variants.length > 1 ? (
                    <>
                      <h3>
                        MoneyWiz has {issue.category.variants.length === 2 ? "two" : issue.category.variants.length}{" "}
                        categories called “{issue.category.path}”.
                      </h3>
                      <p>A clearer name makes it easier to pick the right category for a transaction.</p>
                    </>
                  ) : (
                    <>
                      <h3>{issue.title}</h3>
                      <p>{issue.proposed.some((op) => op.move && op.only) ? moveCaution : issue.details}</p>
                    </>
                  )}
                  {generated &&
                    issue.proposed.some((op) => data.pendingOps?.some((old) => describe(old) === describe(op))) && (
                      <p className="muted">Included in the suggested plan.</p>
                    )}
                  <CategoryChoice
                    key={signature(issue)}
                    issue={issue}
                    data={data}
                    previous={answers[signature(issue)]}
                    choose={answer}
                  />
                </>
              ) : (
                <>
                  <h3>{questions.length ? "You reached the end of the review." : "No category questions left."}</h3>
                  {questions.length > 0 && (
                    <p>
                      {questions.length - skipped} answered, {skipped} skipped.{" "}
                      {ops.length > 0 ? "Check your choices below." : "No changes to apply."}
                    </p>
                  )}
                </>
              )}
              <div className="cat-buttons">
                {cursor > 0 && (
                  <button
                    type="button"
                    className="cat-btn"
                    onClick={() => {
                      reset();
                      setCursor(cursor - 1);
                    }}
                  >
                    Back
                  </button>
                )}
                {questions[cursor - 1] && answers[signature(questions[cursor - 1])] && (
                  <button type="button" className="cat-btn" onClick={undoLast}>
                    Undo last answer
                  </button>
                )}
                {issue && (
                  <button type="button" className="cat-btn" onClick={() => answer("skip")}>
                    Skip for now
                  </button>
                )}
                {kept.length > 0 && (
                  <button
                    type="button"
                    className="cat-btn"
                    onClick={() => {
                      reset();
                      setKept([]);
                      setCursor(0);
                    }}
                  >
                    Review kept choices
                  </button>
                )}
              </div>
            </section>
            {(optional || queue(true).length > 0) && (
              <div className="other-categories">
                {!optional && (
                  <p>
                    {unchanged} other MoneyWiz {unchanged === 1 ? "category" : "categories"} left unchanged. These names
                    do not need to match your budget.
                  </p>
                )}
                <button
                  type="button"
                  className="cat-btn"
                  onClick={() => {
                    reset();
                    setOptional(!optional);
                    setCursor(firstOpen(queue(!optional)));
                  }}
                >
                  {optional ? "Back to main questions" : "Review other names"}
                </button>
              </div>
            )}
          </>
        )}
      </fieldset>
      <div className="panel cat-panel category-plan" ref={plan} hidden={!ops.length && !done && !error && !phase}>
        {phase && <output className="fix-batch-status">{phase}</output>}
        {done && <output className="fix-batch-status">{done}</output>}
        {error && (
          <p className="fix-batch-error" role="alert">
            <strong>Could not finish this step.</strong> {error}
          </p>
        )}
        {ops.length > 0 && (
          <>
            <h3>
              {preview ? "Preview ready" : saved ? "Saved plan" : "Your plan"} · {ops.length}{" "}
              {ops.length === 1 ? "change" : "changes"}
            </h3>
            {preview && <p>MoneyWiz is unchanged. Check the changes below before you confirm.</p>}
            <ol className="cat-list" aria-label="picked changes">
              {ops.map((op, i) => (
                <li key={`${i}|${describe(op)}`}>{describeSelection(op, data)}</li>
              ))}
            </ol>
            {ops.some((op) => op.move && op.only) && <p>{moveCaution}</p>}
            {blocked && (
              <p role="alert">
                This plan includes split transactions. Review those separately before moving categories.
              </p>
            )}
            {!preview && !blocked && (
              <button type="button" className="cat-btn primary" disabled={busy} aria-busy={!!phase} onClick={doPreview}>
                {previewLabel}
              </button>
            )}
            {preview && !confirming && !blocked && (
              <fieldset className="cat-confirm" aria-label="confirm apply" disabled={busy}>
                <p>
                  Cashcast makes a backup and tests the plan on a copy. MoneyWiz closes for the update and reopens
                  afterward.
                </p>
                <button type="button" className="cat-btn primary" onClick={() => doApply("migrate")}>
                  Back up and apply
                </button>
                <button type="button" className="cat-btn" onClick={reset}>
                  Cancel
                </button>
                <details>
                  <summary>Preview details</summary>
                  <p aria-label="plan preview">{previewSummary(preview.output, ops)}</p>
                </details>
              </fieldset>
            )}
          </>
        )}
      </div>
      {data.origins && <OriginHistory origins={data.origins} busy={busy} />}
      {!saved && (
        <details className="category-table">
          <summary>See all categories and edit other names</summary>
          <TableWrap>
            <table aria-label="MoneyWiz and cashcast categories">
              <thead>
                <tr>
                  <th scope="col">MoneyWiz category</th>
                  <th scope="col">cashcast category</th>
                  <th scope="col" className="num">
                    Rows
                  </th>
                  <th scope="col">Change</th>
                </tr>
              </thead>
              <tbody>
                {data.categories.map((c) => {
                  const s = status(c);
                  const p = picks[c.path] ?? { mode: "keep", value: "" };
                  return (
                    <tr key={c.path}>
                      <td>
                        {c.path}
                        <div className="muted cat-kind">{c.kind}</div>
                      </td>
                      <td>
                        {c.cashcast ?? <span className="muted">none</span>}
                        <div>
                          <span className={`chip cat-${s.tone}`}>{s.label}</span>
                        </div>
                        {c.suggested.map((i) => (
                          <p key={i} className="muted cat-why">
                            {data.suggestions[i]?.ops.length
                              ? data.suggestions[i].ops.some((op) => op.move && op.only)
                                ? moveCaution
                                : data.suggestions[i].reason
                              : null}
                          </p>
                        ))}
                      </td>
                      <td className="num">{c.rows}</td>
                      <td>
                        {c.shared ? (
                          <span className="muted">Reviewed under shared names</span>
                        ) : (
                          <div className="cat-change">
                            <select
                              disabled={busy}
                              aria-label={`change ${c.path}`}
                              value={p.mode}
                              onChange={(e) => pick(c.path, { mode: e.target.value as Mode, value: "" })}
                            >
                              <option value="keep">Keep</option>
                              <option value="rename">Rename</option>
                              <option value="merge">Merge into…</option>
                              {data.missing.length > 0 && <option value="map">Match to cashcast…</option>}
                            </select>
                            {p.mode === "rename" && (
                              <input
                                disabled={busy}
                                aria-label={`new name for ${c.path}`}
                                value={p.value}
                                placeholder="New name"
                                onChange={(e) => pick(c.path, { ...p, value: e.target.value })}
                              />
                            )}
                            {(p.mode === "merge" || p.mode === "map") && (
                              <select
                                disabled={busy}
                                aria-label={`target for ${c.path}`}
                                value={p.value}
                                onChange={(e) => pick(c.path, { ...p, value: e.target.value })}
                              >
                                <option value="">Pick one</option>
                                {(p.mode === "merge" ? targets(c) : data.missing).map((t) => (
                                  <option key={t} value={t}>
                                    {t}
                                  </option>
                                ))}
                              </select>
                            )}
                          </div>
                        )}
                      </td>
                    </tr>
                  );
                })}
                {data.missing.map((m) => (
                  <tr key={`missing-${m}`}>
                    <td>
                      <span className="muted">none</span>
                    </td>
                    <td>
                      {m.split("/").join(" > ")}
                      <div>
                        <span className="chip cat-warn">Missing in MoneyWiz</span>
                      </div>
                    </td>
                    <td className="num">0</td>
                    <td>
                      <label className="cat-check">
                        <input
                          disabled={busy}
                          type="checkbox"
                          checked={adds.includes(m)}
                          onChange={(e) => {
                            setAdds(e.target.checked ? [...adds, m] : adds.filter((a) => a !== m));
                            reset();
                          }}
                        />{" "}
                        Add to MoneyWiz
                      </label>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </TableWrap>
        </details>
      )}
      {(backup || data.lastApplied) && (
        <div className="panel cat-panel" aria-label="last change">
          <h3>Last change</h3>

          <p>
            Backup <code>{backup ?? data.lastApplied?.backup ?? "none recorded"}</code>
          </p>
          {data.lastApplied &&
            (confirming === "undo" ? (
              <div className="cat-buttons" aria-busy={busy}>
                <button type="button" className="cat-btn primary" disabled={busy} onClick={() => doApply("rollback")}>
                  {busy ? "Undoing…" : "Yes, undo it"}
                </button>
                <button type="button" className="cat-btn" onClick={() => setConfirming(null)}>
                  Cancel
                </button>
              </div>
            ) : (
              <button
                type="button"
                className="cat-btn"
                disabled={busy}
                onClick={() => {
                  reset();
                  setConfirming("undo");
                }}
              >
                Undo last change
              </button>
            ))}
        </div>
      )}
    </section>
  );
}
