import { useId, useState } from "react";

/** Type to filter the categories, arrows to move, Enter to pick. The table and the card share it. */
export function CategoryPicker({
  cents,
  currency,
  matches,
  catKinds,
  onPick,
  onCancel,
}: {
  cents: number;
  currency: string;
  matches: (query: string) => string[];
  catKinds: Record<string, string>;
  onPick: (category: string) => void;
  onCancel: () => void;
}) {
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  const list = useId();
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
