import { type ReactNode, useState } from "react";
import { LoadLine, reading } from "../LoadStatus";
import { weekdayLabel } from "../format";
import { Markdown } from "../markdown";
import type { Plan } from "../types";
import { ReviewCache, type ReviewStore, failedParts, reviewStore, useReviewRead } from "../useReviewRead";
import { useSessionRun } from "../useSessionRun";
import { SessionTimeline } from "./SessionTimeline";
import { LackingNote, StaleNote, staleState } from "./StaleNote";
import { paymentReady, sessionFailures, syncStage, useLocalDay } from "./Weekly";
import { WeeklyToday } from "./WeeklyToday";
import { bankHistory, evidence, knownReview, monthlyProgress, topics } from "./monthlyProgress";
import { ReportButton } from "./reportParts";
import { sessionMarkdown } from "./sessionMarkdown";
import "./monthlyReview.css";

/** Keep the reads of one mounted shell. Replacing the plan reads again, with the old data shown. */
export function MonthlySession({ plan, children }: { plan: Plan; children: ReactNode }) {
  const [session, setSession] = useState<{ plan: Plan; cache: ReviewStore }>(() => ({ plan, cache: reviewStore() }));
  if (session.plan !== plan) setSession({ plan, cache: { ...session.cache, version: session.cache.version + 1 } });
  return <ReviewCache.Provider value={session.cache}>{children}</ReviewCache.Provider>;
}

export function MonthlyReview({ plan }: { plan: Plan }) {
  const user = plan.user.name;
  const today = useLocalDay();
  const run = useSessionRun(user);
  const failed = sessionFailures(run).length > 0;
  const read = useReviewRead({ user, today, run, failed, view: "monthly" });
  const busy = read.running || reading(read);
  const { current, weekly } = read;
  const lacking = weekly ? failedParts(weekly) : [];
  // `loaded` is a whole report as of its own read; `fresh` says it is a read of the present inputs.
  const loaded =
    !!current &&
    current.user.name === user &&
    !!weekly &&
    weekly.user.name === user &&
    weekly.live &&
    weekly.numbersAsOf === weekly.today;
  // Kept copies of different days still show, but never count as one current read.
  const sameDay = loaded && current.today === weekly.today;
  const fresh = sameDay && read.verified && weekly.today === today;
  const sync = weekly?.status?.checks.find((c) => c.id === "reminders-sync");
  const listed =
    loaded &&
    sameDay &&
    !(sync ? sync.state !== "pass" : run?.failed.includes(syncStage)) &&
    paymentReady(weekly) &&
    !weekly.actions.stale &&
    weekly.actions.asOf === weekly.today;
  const ready = fresh && listed;
  const history = bankHistory(loaded ? weekly : undefined);
  const review = loaded ? monthlyProgress(weekly, listed) : undefined;
  const known = loaded && knownReview(current);
  const source = loaded ? current.sections.find((s) => s.id === "review") : undefined;
  const text = sessionMarkdown("review", source?.markdown ?? "");
  const signals = text.replace(/^\d+\. [^:\n]+: .+$/gm, "").replace(/^Next review: \*\*[^\n]*\*\*\.$/m, "");
  const date = loaded ? current.headline.nextReview : undefined;
  const waiting = busy && !loaded;
  // An earlier read counts no step as done: it says nothing about the present records.
  const complete = fresh && known && review?.complete;
  const next = complete && weekly?.actions.payments?.find((row) => row.status === "Pay" || row.status === "Transfer");
  const status = run?.running
    ? `Checking ${run.stage || "records"}…`
    : busy
      ? `${read.step?.label || (loaded ? "Refreshing monthly records" : "Checking monthly records")}…`
      : failed
        ? `Checks on hold · ${run?.failed.join(", ")}`
        : !fresh
          ? loaded
            ? "Records from an earlier read."
            : "Current records unavailable."
          : lacking.length
            ? "Some records could not be read."
            : !ready
              ? "Payment checks are incomplete. Cashcast will retry on refresh."
              : "Current records loaded.";
  return (
    <section className="monthly">
      <div className="page-head">
        <h2>Monthly review</h2>
        {(!busy || loaded) && (
          <span className="review-date">
            Next review {date ? <time dateTime={date}>{weekdayLabel(date)}</time> : "unavailable"}
          </span>
        )}
      </div>
      {read.error && (
        <LoadLine
          read={{ ...read, data: weekly, loading: false, refreshing: false }}
          what="Reading the monthly review"
          failed="Could not read the monthly review."
          minHeight="0"
        />
      )}
      {loaded && !fresh && (
        <StaleNote readAt={read.readAt} state={staleState(!!run?.running, failed || !!read.error, busy)} />
      )}
      <LackingNote parts={lacking} />
      <SessionTimeline
        label="Monthly progress"
        detail={status}
        steps={[
          {
            label: "Check records",
            state: busy ? "running" : fresh && !lacking.length ? "done" : "blocked",
            hint: run?.done.length ? `Completed · ${run.done.join(", ")}` : undefined,
            href: "#/weekly",
          },
          {
            label: "Bank history",
            state: waiting ? "remaining" : fresh && history.complete ? "done" : "blocked",
            hint: waiting ? undefined : history.hint,
            href: "#/banksync",
          },
          {
            label: "Monthly records",
            state: waiting ? "remaining" : complete ? "done" : review?.decisions.length ? "input" : "blocked",
            hint: !fresh ? undefined : known ? review?.summary : "Monthly review format unavailable.",
            href: review?.decisions.length ? review.decisions[0].href : undefined,
          },
          {
            label: "After the review",
            state: waiting ? "remaining" : !complete ? "blocked" : next ? "input" : "done",
            hint: !complete
              ? undefined
              : next
                ? ready
                  ? `${next.subject} · ${next.next}`
                  : `${next.subject} · check again before you act`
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
      {loaded && weekly.cardReviews?.length ? (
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
      {listed && known && signals.replace(/^## .*$/m, "").trim() && (
        <details className="panel print-detail monthly-signals">
          <summary>Forecast and data signals</summary>
          <Markdown text={signals} skipTitle lift={1} />
        </details>
      )}
      {listed && history.complete && !known && source && (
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
            const [was, why] = review?.results[topic] ?? [waiting ? "Checking…" : "Unavailable", ""];
            const [state, reason] = !fresh && was === "Verified" ? ["Unverified", `Earlier read: ${why}`] : [was, why];
            return (
              <li key={topic} aria-busy={waiting}>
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
