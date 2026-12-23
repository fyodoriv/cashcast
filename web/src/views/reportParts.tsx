import { type ReactNode, useEffect, useRef, useState } from "react";
import { TableWrap } from "../TableWrap";
import { dayLabel, fiveDayOk, friendlyDates } from "../format";
import type { ActionsBlock, CalendarStep, FiveDayRow } from "../types";

/** One sticky row of in-page links. The section on screen is marked, and its link stays in view. */
export function SectionNav({ items }: { items: { id: string; label: string }[] }) {
  const [current, setCurrent] = useState(items[0]?.id ?? "");
  const row = useRef<HTMLElement>(null);
  const ids = items.map((i) => i.id).join(" ");

  useEffect(() => {
    const read = () => {
      const top = (row.current?.getBoundingClientRect().bottom ?? 0) + 24;
      let on = "";
      for (const id of ids.split(" ")) {
        const block = document.getElementById(`report-${id}`);
        if (block && (on === "" || block.getBoundingClientRect().top <= top)) on = id;
      }
      if (on) setCurrent(on);
    };
    read();
    // Capture: the page may scroll inside a container, and scroll events do not bubble.
    window.addEventListener("scroll", read, { passive: true, capture: true });
    return () => window.removeEventListener("scroll", read, { capture: true });
  }, [ids]);

  useEffect(() => {
    const nav = row.current;
    const link = nav?.querySelector<HTMLElement>(`a[data-id="${current}"]`);
    // Only the row itself moves sideways, never the page.
    if (nav && link) nav.scrollLeft = link.offsetLeft - (nav.clientWidth - link.offsetWidth) / 2;
  }, [current]);

  return (
    <nav ref={row} className="report-nav" aria-label="sections of this report">
      {items.map((i) => (
        <a
          key={i.id}
          data-id={i.id}
          href={`#report-${i.id}`}
          aria-current={i.id === current ? "location" : undefined}
          onClick={(e) => jump(e, i.id)}
        >
          {i.label}
        </a>
      ))}
    </nav>
  );
}

// The page's own hash holds the view (#/weekly), so an in-page jump scrolls without touching it.
function jump(e: React.MouseEvent, id: string) {
  e.preventDefault();
  document.getElementById(`report-${id}`)?.scrollIntoView?.({ block: "start" });
}

export function Block({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  return (
    <section id={`report-${id}`} className="panel report-block" aria-labelledby={`report-${id}-h`}>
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

/** The proposed actions: when, action, why, and the plan B. A stale set says so. */
export function ActionsTable({ block, only }: { block: ActionsBlock; only?: (when: string) => boolean }) {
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
        <TableWrap>
          <table>
            <thead>
              <tr>
                <th scope="col">When</th>
                <th scope="col">Action</th>
                <th scope="col">Why</th>
                <th scope="col">Plan B</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((r) => (
                <tr key={`${r.when}-${r.action}`}>
                  <td>{r.when}</td>
                  <td>
                    <b>{r.action}</b>
                  </td>
                  <td>{r.why}</td>
                  <td>{r.planB}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </TableWrap>
      )}
    </>
  );
}

/** The five calendar days rule: each investment account's dates and the cause when one fails. */
export function FiveDayTable({ rows }: { rows: FiveDayRow[] }) {
  if (rows.length === 0)
    return <p className="banner">No account has dated checks yet, so no account counts as verified.</p>;
  return (
    <TableWrap>
      <table>
        <thead>
          <tr>
            <th scope="col">Account</th>
            <th scope="col">Holdings</th>
            <th scope="col">Balance</th>
            <th scope="col">Pending orders</th>
            <th scope="col">Status</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.account}>
              <td>{r.account}</td>
              <td>{friendlyDates(r.holdings)}</td>
              <td>{friendlyDates(r.balance)}</td>
              <td>{friendlyDates(r.orders)}</td>
              <td className={fiveDayOk(r.status) ? "ok" : "low"}>
                <b>{r.status}</b>
                {r.cause && <span className="muted"> · {friendlyDates(r.cause)}</span>}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </TableWrap>
  );
}

export function Calendar({ steps }: { steps: CalendarStep[] }) {
  if (steps.length === 0) return <p className="muted">No dated steps.</p>;
  return (
    <TableWrap>
      <table>
        <thead>
          <tr>
            <th scope="col">By</th>
            <th scope="col">Step</th>
            <th scope="col">Why</th>
            <th scope="col">Plan B</th>
            <th scope="col">Done</th>
          </tr>
        </thead>
        <tbody>
          {steps.map((s) => (
            <tr key={`${s.by}-${s.title}`}>
              <td>{s.by ? dayLabel(s.by) : "—"}</td>
              <td>
                <b>{s.title}</b> · {s.action}
              </td>
              <td>{s.why}</td>
              <td>{s.planB}</td>
              <td>{s.done ? "Yes" : "Not yet"}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </TableWrap>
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
