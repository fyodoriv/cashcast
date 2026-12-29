import { type ReactNode, useState } from "react";
import { reading } from "../LoadStatus";
import { weekdayLabel } from "../format";
import { Markdown } from "../markdown";
import type { Plan } from "../types";
import { ReviewCache, type ReviewStore, useReviewRead } from "../useReviewRead";
import { useSessionRun } from "../useSessionRun";
import { SessionTimeline } from "./SessionTimeline";
import { paymentReady, sessionFailures, syncStage, useLocalDay } from "./Weekly";
import { WeeklyToday } from "./WeeklyToday";
import { bankHistory, evidence, knownReview, monthlyProgress, topics } from "./monthlyProgress";
import { ReportButton } from "./reportParts";
import { sessionMarkdown } from "./sessionMarkdown";
import "./monthlyReview.css";

/** Keep one report per mounted shell plan. Replacing the plan drops the read. */
export function MonthlySession({ plan, children }: { plan: Plan; children: ReactNode }) {
  const [session, setSession] = useState<{ plan: Plan; cache: ReviewStore }>({ plan, cache: { version: 0 } });
  if (session.plan !== plan) setSession({ plan, cache: { version: session.cache.version + 1 } });
  return <ReviewCache.Provider value={session.cache}>{children}</ReviewCache.Provider>;
}

export function MonthlyReview({ plan }: { plan: Plan }) {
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
    current.today === today &&
    weekly?.user.name === user &&
    weekly.live &&
    weekly.today === today &&
    weekly.numbersAsOf === today;
  const sync = weekly?.status?.checks.find((c) => c.id === "reminders-sync");
  const ready =
    fresh &&
    !(sync ? sync.state !== "pass" : run?.failed.includes(syncStage)) &&
    paymentReady(weekly) &&
    !weekly.actions.stale &&
    weekly.actions.asOf === today;
  const history = bankHistory(fresh ? weekly : undefined);
  const review = fresh ? monthlyProgress(weekly, ready) : undefined;
  const known = fresh && knownReview(current);
  const source = fresh ? current.sections.find((s) => s.id === "review") : undefined;
  const text = sessionMarkdown("review", source?.markdown ?? "");
  const signals = text.replace(/^\d+\. [^:\n]+: .+$/gm, "").replace(/^Next review: \*\*[^\n]*\*\*\.$/m, "");
  const date = fresh ? current.headline.nextReview : undefined;
  const complete = known && review?.complete;
  const next = complete && weekly?.actions.payments?.find((row) => row.status === "Pay" || row.status === "Transfer");
  const status = run?.running
    ? `Checking ${run.stage || "records"}…`
    : busy
      ? `${read.step?.label || "Checking monthly records"}…`
      : failed
        ? `Checks on hold · ${run?.failed.join(", ")}`
        : !fresh
          ? "Current records unavailable."
          : !ready
            ? "Payment checks are incomplete. Cashcast will retry on refresh."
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
            label: "Monthly records",
            state: busy ? "remaining" : complete ? "done" : review?.decisions.length ? "input" : "blocked",
            hint: !fresh ? undefined : known ? review?.summary : "Monthly review format unavailable.",
            href: review?.decisions.length ? review.decisions[0].href : undefined,
          },
          {
            label: "After the review",
            state: busy ? "remaining" : !complete ? "blocked" : next ? "input" : "done",
            hint: !complete
              ? undefined
              : next
                ? `${next.subject} · ${next.next}`
                : "See the current forecast and investment strategy.",
            href: complete ? (next ? "#/weekly" : "#/forecast") : undefined,
          },
        ]}
      />
      {review && (
        <section className="panel monthly-decisions" aria-label="Owner decisions">
          {review.decisions.length ? (
            <>
              <h3>Decisions for you</h3>
              {review.decisions.map(({ label, href }) => (
                <a className="route-link" href={href} key={href}>
                  {label}
                </a>
              ))}
            </>
          ) : (
            <p>{complete ? "No decisions needed." : "No decisions identified so far."}</p>
          )}
        </section>
      )}
      {fresh && weekly.cardReviews?.length ? (
        <WeeklyToday cards={weekly.cardReviews} today={today} ready={ready} />
      ) : null}
      {!busy && !failed && !complete && <ReportButton onClick={read.reload}>Refresh checks</ReportButton>}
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
      {ready && known && signals.replace(/^## .*$/m, "").trim() && (
        <details className="panel print-detail monthly-signals">
          <summary>Forecast and data signals</summary>
          <Markdown text={signals} skipTitle lift={1} />
        </details>
      )}
      {ready && history.complete && !known && source && (
        <article className="panel">
          <Markdown text={text} skipTitle lift={1} />
        </article>
      )}
      <details className="monthly-evidence print-detail">
        <summary>Automatic checks</summary>
        <p className="muted">
          Cashcast rechecks these sources on refresh. Missing evidence stays unverified. No account changes or payments
          are made.
        </p>
        <ol className="review-list" aria-label="Monthly checks">
          {topics.map((topic) => {
            const [id, label] = evidence[topic];
            const [state, reason] = review?.results[topic] ?? [busy ? "Checking…" : "Unavailable", ""];
            return (
              <li key={topic} aria-busy={busy}>
                <div>
                  <h3>
                    {topic === "Statements" ? "Card payment review" : topic}{" "}
                    <span className="monthly-outcome" data-outcome={state}>
                      {state}
                    </span>
                  </h3>
                  {reason && <p className="muted">{reason}</p>}
                </div>
                <a className="route-link" href={`#/${id}`}>
                  {label}
                </a>
              </li>
            );
          })}
        </ol>
      </details>
    </section>
  );
}
