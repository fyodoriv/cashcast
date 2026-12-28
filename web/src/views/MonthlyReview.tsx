import { type ReactNode, useContext, useState } from "react";
import { reading } from "../LoadStatus";
import { friendlyDates, weekdayLabel } from "../format";
import { Markdown } from "../markdown";
import type { Plan } from "../types";
import { ReviewCache, type ReviewStore, useReviewRead } from "../useReviewRead";
import { useSessionRun } from "../useSessionRun";
import { SessionTimeline } from "./SessionTimeline";
import { paymentReady, sessionFailures, useLocalDay } from "./Weekly";
import { type MonthlyMarks, MonthlyProgress, bankHistory } from "./monthlyProgress";
import { ReportButton, jumpToSection } from "./reportParts";
import { sessionMarkdown } from "./sessionMarkdown";
import "./monthlyReview.css";

// Match the engine's step names, never their positions. A new or malformed
// checklist falls back to the source text so no signal or new step is lost.
const evidence: Record<string, [string, string]> = {
  Import: ["banksync", "Bank sync"],
  Statements: ["credit", "Card targets"],
  "Bank minimums": ["alternatives", "Account fees"],
  "Rent charges": ["cashback", "Rent limits"],
  "Credit scores": ["credit", "Credit"],
  "Cash sweep": ["forecast?section=strategy", "Investment checks"],
  "Cash back": ["cashback", "Card rewards"],
  Budget: ["budget", "Budget"],
};

const empty: MonthlyMarks = { scope: "", reviewed: [], total: 0 };

/** Shell-instance marks survive a visit to evidence. A plan reload or person change clears them. */
export function MonthlySession({ plan, children }: { plan: Plan; children: ReactNode }) {
  const [session, setSession] = useState<{ plan: Plan; marks: MonthlyMarks; cache: ReviewStore }>({
    plan,
    marks: empty,
    cache: { version: 0 },
  });
  if (session.plan !== plan) setSession({ plan, marks: empty, cache: { version: session.cache.version + 1 } });
  const toggle = (name: string, scope: string, total: number) =>
    setSession(({ marks, cache }) => {
      const prior = marks.scope === scope ? marks.reviewed : [];
      const reviewed = prior.includes(name) ? prior.filter((item) => item !== name) : [...prior, name];
      return { plan, cache, marks: { scope, total, reviewed } };
    });
  return (
    <ReviewCache.Provider value={session.cache}>
      <MonthlyProgress.Provider value={{ ...session.marks, toggle }}>{children}</MonthlyProgress.Provider>
    </ReviewCache.Provider>
  );
}

export function MonthlyReview({ plan }: { plan: Plan }) {
  const progress = useContext(MonthlyProgress);
  const user = plan.user.name;
  const today = useLocalDay();
  const run = useSessionRun(user);
  const failed = sessionFailures(run).length > 0;
  const read = useReviewRead({ user, today, run, failed, view: "monthly" });
  const busy = read.running || reading(read);
  const { current, weekly } = read.data ?? {};
  const fresh =
    !busy &&
    !failed &&
    !read.error &&
    current?.user.name === user &&
    (!run?.revision || current.today === today) &&
    weekly?.user.name === user &&
    weekly.live &&
    weekly.today === today &&
    weekly.numbersAsOf === today;
  const ready = fresh && paymentReady(weekly) && !weekly.actions.stale && weekly.actions.asOf === today;
  const history = bankHistory(fresh ? weekly : undefined);
  // The shell supplies checklist names and navigation only while the new read is incomplete.
  const source = (fresh ? current : plan).sections.find((s) => s.id === "review");
  const text = sessionMarkdown("review", source?.markdown ?? "");
  const rows = [...text.matchAll(/^\d+\. ([^:\n]+): (.+)$/gm)];
  const names = new Set(rows.map((row) => row[1]));
  const known =
    Object.keys(evidence).every((name) => names.has(name)) &&
    rows.length === names.size &&
    names.size === Object.keys(evidence).length;
  const date = fresh ? current.headline.nextReview : undefined;
  const rest = text.replace(/^\d+\. [^:\n]+: .+$/gm, "").replace(/^Next review: \*\*[^\n]*\*\*\.$/m, date ? "" : "$&");
  // Marks made while checks are incomplete cannot finish a later, verified review.
  const canFinish = ready && current?.today === today && known;
  const canAdvise = canFinish && history.complete;
  const actions = canAdvise
    ? (weekly.actions.payments?.filter((p) => p.status === "Pay" || p.status === "Transfer") ?? [])
    : [];
  const after = !ready
    ? "Payment checks incomplete."
    : !history.complete
      ? "Bank history is incomplete."
      : !canFinish
        ? "Monthly checks are incomplete."
        : actions.length
          ? friendlyDates(
              `${actions[0].subject} · ${actions[0].next}${actions.length > 1 ? ` (+${actions.length - 1} more in Weekly)` : ""}`,
            )
          : "No manual payment due. Review the forecast and investment strategy.";
  const scope = canFinish ? read.key : JSON.stringify(["pending", user, today]);
  const reviewed = progress?.scope === scope ? progress.reviewed : [];
  const next = rows.find(([, name]) => !reviewed.includes(name))?.[1];
  const count = reviewed.length;
  const status = run?.running
    ? `Checking ${run.stage || "records"}…`
    : busy
      ? `${read.step?.label || "Checking monthly records"}…`
      : failed
        ? `Checks on hold · ${run?.failed.join(", ")}`
        : !fresh
          ? "Current records unavailable."
          : !ready
            ? "Payment checks are incomplete. Review open checks in Weekly."
            : "Current records loaded.";
  return (
    <section className="monthly">
      <div className="page-head">
        <h2>Monthly review</h2>
        {!busy && (
          <span className="review-date">
            Next review {date ? <time dateTime={date}>{weekdayLabel(date)}</time> : "unavailable"}
          </span>
        )}
      </div>
      <SessionTimeline
        label="Monthly progress"
        detail={status}
        steps={[
          {
            label: "Check records",
            state: busy ? "running" : fresh ? "done" : "blocked",
            hint: run?.done.length ? `Completed · ${run.done.join(", ")}` : undefined,
            href: "#/weekly",
          },
          {
            label: "Bank history",
            state: busy ? "remaining" : history.complete ? "done" : "blocked",
            hint: busy ? undefined : history.hint,
            href: "#/banksync",
          },
          {
            label: "Monthly checklist",
            state: busy ? "remaining" : !canFinish ? "blocked" : next ? "input" : "done",
            hint: known && fresh ? `${count} of ${rows.length} reviewed${next ? ` · Next: ${next}` : ""}` : undefined,
            onOpen: known && fresh ? () => jumpToSection("monthly-checks") : undefined,
          },
          {
            label: "After the review",
            state: busy ? "remaining" : !canAdvise ? "blocked" : next ? "remaining" : "input",
            hint: busy ? undefined : after,
            href: "#/weekly",
          },
        ]}
      />
      {!busy && !failed && (!ready || !history.complete) && (
        <ReportButton onClick={read.reload}>Refresh checks</ReportButton>
      )}
      <nav className="review-links" aria-label="Related reviews">
        <a className="route-link" href="#/weekly">
          Weekly checks
        </a>
        <a className="route-link" href="#/fixcategories">
          Fix categories
        </a>
        <a className="route-link" href="#/forecast">
          Cash forecast
        </a>
        <a className="route-link" href="#/forecast?section=strategy">
          Investment strategy
        </a>
      </nav>
      {!source ? (
        <p className="banner">Monthly checks are unavailable. Refresh the plan before starting.</p>
      ) : !known && ready ? (
        <article className="panel">
          <Markdown text={text} skipTitle lift={1} />
        </article>
      ) : !known ? (
        <p className="panel" aria-busy={busy}>
          {busy ? "Loading monthly checks…" : "Monthly details unavailable."}
        </p>
      ) : (
        <>
          {ready && rest.replace(/^## .*$/m, "").trim() && (
            <div className="banner">
              <Markdown text={rest} skipTitle lift={1} />
            </div>
          )}
          {progress && (
            <div className="review-progress">
              <strong aria-live="polite">
                {count === rows.length
                  ? `All ${rows.length} steps reviewed`
                  : `${rows.length - count} of ${rows.length} left to review`}
              </strong>
              <span className="muted">Marks clear on reload. They don’t verify payments or change records.</span>
            </div>
          )}
          <ol id="report-monthly-checks" tabIndex={-1} className="review-list" aria-label="Monthly checks">
            {rows.map(([, name, line]) => {
              const [id, label] = evidence[name];
              return (
                <li key={name} aria-busy={busy}>
                  <div>
                    <h3>{name}</h3>
                    {busy ? (
                      <span className="monthly-loading">Pending</span>
                    ) : ready ? (
                      <Markdown text={line.replace(/^[a-z]/, (letter) => letter.toUpperCase())} />
                    ) : null}
                  </div>
                  <div className="review-controls">
                    <a className="route-link" href={`#/${id}`}>
                      {label}
                    </a>
                    {progress && (
                      <label>
                        <input
                          type="checkbox"
                          aria-label={`${name} reviewed`}
                          checked={reviewed.includes(name)}
                          onChange={() => progress.toggle(name, scope, rows.length)}
                        />
                        Reviewed
                      </label>
                    )}
                  </div>
                </li>
              );
            })}
          </ol>
        </>
      )}
    </section>
  );
}
