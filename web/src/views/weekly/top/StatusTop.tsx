import { type MouseEvent, useEffect } from "react";
import { dayLabel, friendlyDates } from "../../../format";
import type { CheckState, SyncCheck, SyncStatus } from "../../../types";
import { Block } from "../../reportParts";
import { ItemCards, type RichItem, isRich } from "./ItemCards";
import { downloadLines, groupChecks, needWord, oldestMeasured, relDay, splitCause, whoCounts } from "./groups";

const WORD: Record<CheckState, string> = {
  pass: "Pass",
  open: "Open",
  blocked: "Blocked on you",
  unknown: "Unknown",
};

export function StateMark({ state }: { state: CheckState }) {
  // A word and a shape, never colour alone.
  const shape = state === "pass" ? "✓" : state === "unknown" ? "?" : state === "blocked" ? "■" : "▲";
  return (
    <span className={`state state-${state}`}>
      <span aria-hidden="true">{shape}</span> {WORD[state]}
    </span>
  );
}

/** Opens every fold of the page while it prints, then puts them back as they were. */
export function usePrintOpen() {
  useEffect(() => {
    let opened: HTMLDetailsElement[] = [];
    const before = () => {
      opened = [...document.querySelectorAll<HTMLDetailsElement>("details.wt-fold:not([open])")];
      for (const d of opened) d.open = true;
    };
    const after = () => {
      for (const d of opened) d.open = false;
      opened = [];
    };
    window.addEventListener("beforeprint", before);
    window.addEventListener("afterprint", after);
    return () => {
      window.removeEventListener("beforeprint", before);
      window.removeEventListener("afterprint", after);
    };
  }, []);
}

// The page's own hash holds the view (#/weekly), so an in-page jump scrolls without touching it.
function jumpTo(e: MouseEvent, id: string) {
  e.preventDefault();
  const el = document.getElementById(id);
  el?.scrollIntoView?.({ block: "center" });
  el?.focus?.({ preventScroll: true });
}

/** The glance header: finished or not, N of M, who must act, when it was read. */
function Glance({ status, readOn, keptNote }: { status: SyncStatus; readOn?: string; keptNote?: string }) {
  const { overall } = status;
  const left = status.checks.filter((c) => c.state !== "pass");
  const who = whoCounts(left);
  return (
    <div className="wt-glance">
      <output className={`sync-line sync-${overall.style}`}>{overall.line}</output>
      <ul className="wt-facts">
        {left.length > 0 ? (
          <>
            <li>{needWord(who.you, "you")}</li>
            <li>{needWord(who.agent, "the agent")}</li>
          </>
        ) : (
          <li>Nothing needs you or the agent</li>
        )}
        {keptNote ? (
          <li>These checks were measured at {keptNote}, not now.</li>
        ) : (
          readOn && <li>Read {dayLabel(readOn)}</li>
        )}
        {status.baselineOn && <li>Week start read {dayLabel(status.baselineOn)}</li>}
      </ul>
    </div>
  );
}

function OpenCard({ c, hasBase }: { c: SyncCheck; hasBase: boolean }) {
  const { lead, rest } = splitCause(c.why);
  const you = c.state === "blocked" || c.next.who === "you";
  const raw: unknown[] = c.items ?? [];
  const rich = raw.length > 0 && raw.every(isRich) ? (raw as RichItem[]) : null;
  const items = rich ? [] : (c.items ?? []);
  return (
    <li id={`check-${c.id}`} tabIndex={-1} className={`wt-card wt-card-${c.state}${rich ? " wt-card-wide" : ""}`}>
      <div className="wt-card-head">
        <StateMark state={c.state} />
        <h4 className="wt-card-title">{c.label}</h4>
      </div>
      <p className="wt-card-count">
        Now <b>{friendlyDates(c.value)}</b> · goal {c.target}
        {hasBase && c.baseline && <> · at week start {friendlyDates(c.baseline)}</>}
        {c.measuredOn && <span className="muted"> · read {dayLabel(c.measuredOn)}</span>}
      </p>
      {lead && <p className="wt-card-line">{friendlyDates(lead)}</p>}
      {(rest.length > 0 || items.length > 0) && (
        <ul className="wt-cause">
          {rest.map((r) => (
            <li key={r}>{friendlyDates(r)}</li>
          ))}
          {items.map((i) => (
            <li key={i.name}>
              {i.name}: {i.count}. {i.next.text} ({i.next.who === "you" ? "you" : "agent"})
            </li>
          ))}
        </ul>
      )}
      {rich && <ItemCards heading={c.label} items={rich} />}
      <div className="wt-card-foot">
        <p className="wt-card-next">
          <span className={`wt-who ${you ? "wt-who-you" : "wt-who-agent"}`}>{you ? "You" : "Agent"}</span> {c.next.text}
        </p>
        {c.link && (
          <a className="wt-btn" href={c.link}>
            Open
          </a>
        )}
      </div>
    </li>
  );
}

/** Every check that is not finished, as a card. Never folded. */
export function OpenCards({ checks }: { checks: SyncCheck[] }) {
  const hasBase = checks.some((c) => c.baseline);
  return (
    <ul className="wt-cards" aria-label="Checks not finished">
      {checks.map((c) => (
        <OpenCard key={c.id} c={c} hasBase={hasBase} />
      ))}
    </ul>
  );
}

/** One line per group. A group with an open check says so and links to that check. */
function Groups({ checks, today }: { checks: SyncCheck[]; today?: string }) {
  return (
    <ul className="wt-groups" aria-label="Checks by group">
      {groupChecks(checks).map((g) => {
        const oldest = oldestMeasured(g.passed);
        const result =
          g.open.length === 0
            ? `${g.passed.length} of ${g.checks.length} pass`
            : `${g.passed.length} of ${g.checks.length} pass, ${g.open.length} open`;
        const lines = g.name === "Downloads" ? downloadLines(g.passed, today) : [];
        const dl = new Set(
          g.name === "Downloads" ? g.passed.filter((c) => /^(download|balance)-/.test(c.id)).map((c) => c.id) : [],
        );
        return (
          <li key={g.name} className={`wt-group${g.open.length > 0 ? " wt-group-open" : ""}`}>
            {g.passed.length > 0 ? (
              <details className="wt-fold">
                <summary>
                  <span className="wt-g-mark" aria-hidden="true">
                    {g.open.length === 0 ? "✓" : "▲"}
                  </span>
                  <b>{g.name}</b>
                  <span className="wt-g-result">{result}</span>
                  {g.open.length > 0 ? (
                    <span className="wt-g-slot" aria-hidden="true" />
                  ) : (
                    oldest && (
                      <span className="muted wt-g-date">
                        <span className="wt-g-old">oldest </span>read {dayLabel(oldest)}
                      </span>
                    )
                  )}
                </summary>
                <ul className="wt-g-list">
                  {lines.map((l) => (
                    <li key={l.key}>{l.text}</li>
                  ))}
                  {g.passed
                    .filter((c) => !dl.has(c.id))
                    .map((c) => (
                      <li key={c.id}>
                        {c.label}: {friendlyDates(c.value)}
                        {c.measuredOn && <span className="muted"> · read {relDay(c.measuredOn, today)}</span>}
                      </li>
                    ))}
                </ul>
              </details>
            ) : (
              <p className="wt-g-plain">
                <span className="wt-g-mark" aria-hidden="true">
                  ▲
                </span>
                <b>{g.name}</b>
                <span className="wt-g-result">{result}</span>
                <span className="wt-g-slot" aria-hidden="true" />
              </p>
            )}
            {g.open.length > 0 && (
              <a
                className="wt-g-link"
                href={`#check-${g.open[0].id}`}
                onClick={(e) => jumpTo(e, `check-${g.open[0].id}`)}
              >
                Go ↑
                <span className="wt-sr">
                  {" "}
                  to the {g.open.length} open {g.open.length === 1 ? "check" : "checks"} in {g.name}: {g.open[0].label}
                </span>
              </a>
            )}
          </li>
        );
      })}
    </ul>
  );
}

/** The first block: the glance header, the open checks as cards, then the passed checks by group. */
export function StatusTop({
  status,
  readOn,
  today,
  keptNote,
}: { status: SyncStatus; readOn?: string; today?: string; keptNote?: string }) {
  const left = status.checks.filter((c) => c.state !== "pass");
  return (
    <Block id="status" title="Weekly sync status">
      <Glance status={status} readOn={readOn} keptNote={keptNote} />
      {left.length > 0 && <OpenCards checks={left} />}
      {status.checks.length > 0 && <Groups checks={status.checks} today={today} />}
    </Block>
  );
}
