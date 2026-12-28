import { dateLabel, investmentLimit } from "../format";
import type { BankFact, Weekly } from "../types";
import "./weeklyAnswers.css";

const names = { td: "TD", cibc: "CIBC", wealthsimple: "Wealthsimple", scotiabank: "Scotia" };

function current<T>(fact: BankFact<T>, day: string) {
  return fact.asOf === day && fact.source ? fact.value : null;
}

export function AutomaticChecks({ data }: { data: Weekly }) {
  if (!data.live || data.numbersAsOf !== data.today) return null;
  const sync = data.status?.checks.find((c) => c.id === "reminders-sync");
  const pending = data.actions.payments?.filter((p) => p.status === "Hold" || p.status === "Check") ?? [];
  const preview = data.syncPreview;
  const rows = data.automatic ?? [];
  return (
    <section className="automatic-checks" aria-label="Automatic checks">
      <h3>Automatic checks</h3>
      <p>Cashcast checks bank records on refresh. A balance alone cannot confirm a payment.</p>
      {pending.map((p) => (
        <div key={p.subject} className="automatic-row">
          <strong>{p.subject}</strong>
          <span>On hold</span>
          <p>{p.asOf === data.today && p.evidence ? p.evidence : "No confirmation from the bank today."}</p>
        </div>
      ))}
      <h4>Bank records for {dateLabel(data.today)}</h4>
      {!rows.length && <p>No current bank records available.</p>}
      {rows.map((row) => {
        const card = row.kind === "card";
        const balance = current(row.balance, data.today);
        const payment = current(row.payment, data.today);
        const funding = current(row.funding, data.today);
        const scheduled = current(row.scheduled, data.today);
        return (
          <div key={row.provider + row.kind} className="automatic-row">
            <strong>
              {names[row.provider]} {card ? "card" : "chequing"}
            </strong>
            <span>{payment ?? (balance === null ? "Unverified" : "Balance verified")}</span>
            {balance === null ? (
              <p>{row.balance.reason || "No verified balance today."}</p>
            ) : (
              <p>
                {investmentLimit((card ? Math.abs(balance) : balance) / 100)}{" "}
                {card && balance !== 0 ? (balance > 0 ? "owed" : "in credit") : "balance"} · {row.balance.source}
              </p>
            )}
            {card ? (
              <>
                {!payment && (
                  <p>
                    {scheduled === null
                      ? row.scheduled.reason || "No confirmed schedule."
                      : scheduled
                        ? "Scheduled payment found."
                        : "No scheduled payment found."}
                  </p>
                )}
                {funding !== null && (
                  <p>Linked account balance {investmentLimit(funding / 100)}. Available funds may differ.</p>
                )}
              </>
            ) : (
              <p>A deposit must appear in posted activity before it counts toward a transfer.</p>
            )}
          </div>
        );
      })}
      <a href="#/banksync">Bank sync details</a>
      <div className="automatic-row">
        <strong>Reminders and Calendar</strong>
        <span>{sync?.state === "pass" ? "Up to date" : "Sync unverified"}</span>
        {sync?.state !== "pass" && (
          <p>
            {preview
              ? `Local preview includes ${preview.reminders} reminder${preview.reminders === 1 ? "" : "s"} and ${preview.calendar} calendar event${preview.calendar === 1 ? "" : "s"}.`
              : "Local preview unavailable."}{" "}
            This check makes no changes to Apple apps.
          </p>
        )}
      </div>
    </section>
  );
}
