import { type ReactNode, useEffect, useRef, useState } from "react";
import { friendlyDates } from "../format";
import "./reports.css";

type Destination = { id: string; label: string; group?: string; shortcut?: boolean };

/** Keep the route intact. A jump also moves keyboard focus to the selected section. */
export function jumpToSection(id: string) {
  const section = document.getElementById(`report-${id}`);
  section?.scrollIntoView?.({ block: "start" });
  section?.focus({ preventScroll: true });
}

/** Wide screens move common destinations out of the picker into direct links. */
export function SectionNav({ items }: { items: Destination[] }) {
  const [current, setCurrent] = useState(items[0]?.id);
  const [wide, setWide] = useState(() => window.matchMedia?.("(min-width: 1121px)").matches ?? false);
  useEffect(() => {
    const media = window.matchMedia?.("(min-width: 1121px)");
    if (!media) return;
    const update = () => setWide(media.matches);
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, []);
  const row = useRef<HTMLElement>(null);
  const ids = items.map((item) => item.id).join(" ");

  useEffect(() => {
    const sections = ids.split(" ").map((id) => ({ id, block: document.getElementById(`report-${id}`) }));
    const read = () => {
      const top = (row.current?.getBoundingClientRect().bottom ?? 0) + 24;
      let active = sections[0];
      for (const section of sections) {
        if (!section.block) continue;
        const bounds = section.block.getBoundingClientRect();
        if (bounds.top >= window.innerHeight) break;
        // A short section near the end may be unable to scroll to the top.
        if (section.block === document.activeElement && bounds.top >= top - 24) {
          active = section;
          break;
        }
        if (bounds.height && bounds.top <= top) active = section;
      }
      setCurrent(active.id);
    };
    read();
    window.addEventListener("scroll", read, { passive: true, capture: true });
    return () => window.removeEventListener("scroll", read, { capture: true });
  }, [ids]);

  const shortcuts = items.filter((item) => item.shortcut);
  const choices = wide ? items.filter((item) => !item.shortcut) : items;
  const groups = new Map<string, Destination[]>();
  for (const item of choices) {
    const group = item.group ?? "";
    if (!groups.has(group)) groups.set(group, []);
    groups.get(group)?.push(item);
  }
  const activeShortcut = shortcuts.some((item) => item.id === current);
  const go = (id: string) => {
    setCurrent(id);
    jumpToSection(id);
  };
  return (
    <nav ref={row} className="report-nav" aria-label="sections of this report">
      {shortcuts.map((item) => (
        <a
          key={item.id}
          data-id={item.id}
          href={`#report-${item.id}`}
          aria-current={item.id === current ? "location" : undefined}
          onClick={(e) => {
            e.preventDefault();
            go(item.id);
          }}
        >
          {item.label}
        </a>
      ))}
      {choices.length > 0 && (
        <label className="report-picker">
          <span>Section</span>
          <select
            aria-label="Go to section"
            aria-current={activeShortcut ? undefined : "location"}
            value={wide && activeShortcut ? "" : current}
            onChange={(e) => go(e.currentTarget.value)}
          >
            {wide && (
              <option value="" disabled>
                More sections
              </option>
            )}
            {Array.from(groups, ([label, group]) => {
              const options = group.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.label}
                </option>
              ));
              return label ? (
                <optgroup key={label} label={label}>
                  {options}
                </optgroup>
              ) : (
                options
              );
            })}
          </select>
        </label>
      )}
    </nav>
  );
}

/** Printing must include every detail, including those inside another closed fold. */
export function usePrintOpen(selector = ".report details:not([open])") {
  useEffect(() => {
    const opened = new Set<HTMLDetailsElement>();
    const before = () => {
      for (const fold of document.querySelectorAll<HTMLDetailsElement>(selector)) {
        if (fold.open) continue;
        opened.add(fold);
        fold.open = true;
      }
    };
    const after = () => {
      for (const fold of opened) fold.open = false;
      opened.clear();
    };
    window.addEventListener("beforeprint", before);
    window.addEventListener("afterprint", after);
    return () => {
      window.removeEventListener("beforeprint", before);
      window.removeEventListener("afterprint", after);
    };
  }, [selector]);
}

export function Block({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  return (
    <section tabIndex={-1} id={`report-${id}`} className="panel report-block" aria-labelledby={`report-${id}-h`}>
      <h3 id={`report-${id}-h`}>{title}</h3>
      {children}
    </section>
  );
}

export function Lines({ items, empty }: { items: string[]; empty: string }) {
  if (items.length === 0) return <p className="muted">{empty}</p>;
  return (
    <ul className="report-list">
      {items.map((t) => (
        <li key={t}>{friendlyDates(t)}</li>
      ))}
    </ul>
  );
}

/** A button with hover, press and focus states and a busy state (styles: `.report-btn`). */
export function ReportButton(props: { onClick: () => void; busy?: boolean; children: ReactNode }) {
  return (
    <button
      type="button"
      className="report-btn"
      onClick={props.onClick}
      disabled={props.busy}
      aria-busy={props.busy || undefined}
    >
      {props.busy && <span className="report-spin" aria-hidden="true" />}
      {props.children}
    </button>
  );
}
