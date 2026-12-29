import { dayLabel, investmentLimit } from "../format";
import type { CardReview } from "../types";
import { ReportButton } from "./reportParts";
import "./weeklyToday.css";

function bill(card: CardReview, today: string) {
  return card.statement?.asOf === today ? card.statement : null;
}

function Statement({ card, today }: { card: CardReview; today: string }) {
  const row = bill(card, today);
  if (!row) return <>Statement unverified</>;
  return (
    <>
      <strong>{row.remainingCents == null ? "Amount unconfirmed" : investmentLimit(row.remainingCents / 100)}</strong>
      {row.due ? ` due ${dayLabel(row.due)}` : " · Date unconfirmed"}
      <span>{row.autopay === "on" ? "Autopay on" : row.autopay === "off" ? "Autopay off" : "Autopay unverified"}</span>
    </>
  );
}

function amount(cents?: number | null) {
  return cents == null ? "Unconfirmed" : investmentLimit(cents / 100);
}

function Posted({ card, today }: { card: CardReview; today: string }) {
  const verified = card.postedAsOf === today && card.postedCents != null;
  const cents = verified ? card.postedCents : card.referenceAsOf === today ? card.referenceCents : null;
  if (cents == null) return <span>Posted balance unverified</span>;
  return (
    <span>
      {amount(Math.abs(cents))} {cents < 0 ? "credit" : "posted"}
      {!verified && " · unverified"}
    </span>
  );
}

function CardRow({ card, today }: { card: CardReview; today: string }) {
  const statement = bill(card, today);
  const current = statement && card.postedAsOf === today && card.postedCents != null;
  const missing = card.missing ?? [];
  const projected = current || (statement && card.referenceAsOf === today && card.referenceCents != null);
  const scheduled = statement ? card.scheduledCents : null;
  const manual = current ? card.manualCents : null;
  return (
    <div className="statement-row">
      <div>
        <strong>{card.name}</strong>
        <Posted card={card} today={today} />
      </div>
      <div>
        <small>Statement remaining</small>
        <Statement card={card} today={today} />
      </div>
      <div>
        {scheduled != null && <span>Scheduled {amount(scheduled)}</span>}
        {manual != null ? <strong>Manual {amount(manual)}</strong> : <strong>Manual amount on hold</strong>}
        {missing.length > 0 && (
          <details className="card-reason">
            <summary>What’s missing?</summary>
            {missing.join(" ")}
          </details>
        )}
      </div>
      <div>
        <small>Optional target</small>
        {card.targetCents == null ? (
          "No target"
        ) : (
          <>
            <strong>{amount(card.targetCents)}</strong>
            {card.reviewOn && ` · Review ${dayLabel(card.reviewOn)}`}
            {card.closesOn && <span>Estimated close {dayLabel(card.closesOn)}</span>}
            {projected && card.afterBillCents != null && (
              <span>If the bill clears · about {amount(card.afterBillCents)} left</span>
            )}
            {current && card.extraCents != null && <span>Extra after bill {amount(card.extraCents)}</span>}
          </>
        )}
      </div>
    </div>
  );
}

export function WeeklyToday({
  cards,
  today,
  categories,
  pairs,
  ready,
  onChecks,
}: {
  cards: CardReview[];
  today: string;
  categories?: boolean;
  pairs?: boolean;
  ready: boolean;
  onChecks?: () => void;
}) {
  const deadline = (card: CardReview) => bill(card, today)?.due ?? "9999";
  const sorted = [...cards].sort((a, b) => deadline(a).localeCompare(deadline(b)));
  return (
    <section className="panel weekly-today" aria-label={ready || !onChecks ? "Card payments" : "Today"}>
      <h3>{ready || !onChecks ? "Card payments" : "Today"}</h3>
      {!ready && (
        <p>
          <strong>Payment instructions are on hold.</strong> Statement deadlines still apply.
        </p>
      )}
      <div className="today-links">
        {categories && (
          <a className="route-link" href="#/fixcategories">
            Fix categories
          </a>
        )}
        {pairs && (
          <a className="route-link" href="#/fixcategories?group=transfers-to-check">
            Review transfers
          </a>
        )}
        {onChecks ? (
          <ReportButton onClick={onChecks}>View payment checks</ReportButton>
        ) : (
          <a className="route-link" href="#/weekly">
            View weekly payment checks
          </a>
        )}
      </div>
      <div className="statement-row statement-head">
        <span>Card</span>
        <span>Statement remaining</span>
        <span>Bill coverage</span>
        <span>Optional target</span>
      </div>
      {sorted.map((card, i) => (
        <CardRow key={`${card.name}-${i}`} card={card} today={today} />
      ))}
      <p className="statement-note">
        Manual is the bill left after scheduled payments. Extra is the optional amount above your target once the full
        bill is covered. Pending charges can change the estimate. Autopay alone does not confirm a payment.
      </p>
    </section>
  );
}
