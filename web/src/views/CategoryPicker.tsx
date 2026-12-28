import { useId, useState } from "react";

export type CategoryKind = "expense" | "income";
export type CategoryChoice = { path: string; label: string; draft?: boolean; kind: string };
const clean = (value: string) => value.trim().replace(/\s+/g, " ");
export const categoryKey = (value: string) => value.split("/").map(clean).join("/").toLowerCase();

/** Type to filter the categories, arrows to move, Enter to pick. The table and the card share it. */
export function CategoryPicker({
  cents,
  currency,
  matches,
  catKinds,
  catalog,
  current,
  onCreate,
  onPick,
  onCancel,
}: {
  cents: number;
  currency: string;
  matches: (query: string) => string[];
  catKinds: Record<string, string>;
  catalog: CategoryChoice[];
  current: string;
  onCreate: (path: string, kind: CategoryKind) => void;
  onPick: (category: string) => void;
  onCancel: () => void;
}) {
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [kind, setKind] = useState<CategoryKind>(cents > 0 ? "income" : "expense");
  const parents = catalog.filter(
    (c) => !c.draft && (c.kind === "income" || c.kind === "expense") && c.path.split("/").length < 9,
  );
  const [parentLabel, setParent] = useState("");
  const parent = parents.find((c) => c.label === parentLabel);
  const leaf = clean(name);
  const path = parent ? `${parent.path}/${leaf}` : leaf;
  const existing = catalog.filter((c) => categoryKey(c.path) === categoryKey(path));
  const invalid = leaf.includes("/") || categoryKey(path) === "none" || [...name].some((c) => c.charCodeAt(0) < 32);
  const list = useId();
  if (adding)
    return (
      <div className="fix-picker fix-new">
        <label>
          Parent category
          <select className="fix-input" value={parentLabel} onChange={(e) => setParent(e.target.value)}>
            <option value="">Top level</option>
            {parents.map((c) => (
              <option key={c.label} value={c.label}>
                {c.label}
              </option>
            ))}
          </select>
        </label>
        {!parent && (
          <label>
            Category type
            <select className="fix-input" value={kind} onChange={(e) => setKind(e.target.value as CategoryKind)}>
              <option value="expense">Expense</option>
              <option value="income">Income</option>
            </select>
          </label>
        )}
        <label>
          New category name
          <input
            // biome-ignore lint/a11y/noAutofocus: the owner opened this field
            autoFocus
            className="fix-input"
            value={name}
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") setAdding(false);
            }}
          />
        </label>
        {invalid ? (
          <span role="alert">Use a single name. Choose the parent above and avoid the reserved name “none”.</span>
        ) : existing.length ? (
          <>
            <span>Already in your categories</span>
            {existing.map((c) => (
              <button type="button" className="fix-btn" key={c.label} onClick={() => onPick(c.label)}>
                Use {c.label}
              </button>
            ))}
          </>
        ) : (
          <>
            <span className="muted">
              {leaf && (
                <strong>
                  {path} · {parent?.kind ?? kind}.{" "}
                </strong>
              )}
              Created in MoneyWiz only when you apply this batch.
            </span>
            <button
              type="button"
              className="fix-btn primary"
              disabled={!leaf}
              onClick={() => onCreate(path, (parent?.kind ?? kind) as CategoryKind)}
            >
              Create and select
            </button>
          </>
        )}
        <button type="button" className="fix-btn" onClick={() => setAdding(false)}>
          Back to categories
        </button>
      </div>
    );

  const rows = matches(query);
  const size = (Math.abs(cents) / 100).toLocaleString("en-CA", { style: "currency", currency: currency || "CAD" });
  return (
    <div className="fix-picker">
      <input
        // biome-ignore lint/a11y/noAutofocus: the owner just pressed the picker key
        autoFocus
        role="combobox"
        aria-label="Category"
        aria-expanded="true"
        aria-controls={list}
        className="fix-input"
        value={query}
        placeholder="Type to filter categories"
        onChange={(e) => {
          setQuery(e.target.value);
          setAt(0);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") setAt(Math.min(rows.length - 1, at + 1));
          else if (e.key === "ArrowUp") setAt(Math.max(0, at - 1));
          else if (e.key === "Enter" && rows[at]) onPick(rows[at]);
          else if (e.key === "Escape") onCancel();
          else return;
          e.preventDefault();
        }}
      />
      <button
        type="button"
        className="fix-btn"
        onClick={() => {
          const parts = query.split("/");
          const base = parts.length > 1 ? parts.slice(0, -1).join("/") : current.split("/").slice(0, -1).join("/");
          const choices = parents.filter((c) => categoryKey(c.path) === categoryKey(base));
          setParent(choices.length === 1 ? choices[0].label : "");
          setName(parts.length > 1 && choices.length !== 1 ? query : (parts.at(-1) ?? ""));
          setAdding(true);
        }}
      >
        New category
      </button>
      <ul id={list} aria-label="Matching categories" className="fix-options">
        {rows.map((c, i) => (
          <li key={c}>
            {query === "" && cents !== 0 && i === 0 && catKinds[c] === (cents > 0 ? "income" : "expense") && (
              <div className="muted fix-detail">
                Likely for {size} {cents > 0 ? "coming in" : "going out"}
              </div>
            )}
            <button
              type="button"
              className="fix-option"
              aria-current={i === at || undefined}
              tabIndex={-1}
              onClick={() => onPick(c)}
            >
              {c}
            </button>
          </li>
        ))}
        {rows.length === 0 && <li className="muted">No category matches.</li>}
      </ul>
      <button type="button" className="fix-btn" onClick={onCancel}>
        Cancel
      </button>
    </div>
  );
}
