import type { SyncCheck, SyncStatus } from "../types";
import { ReportButton } from "./reportParts";
import "./accountChecks.css";

function destination(check: SyncCheck, open: () => void) {
  switch (check.id) {
    case "category-decisions":
      return [
        "Purchases to classify",
        "Compare the merchant and suggested category for each purchase.",
        <a key="categories" className="route-link" href="#/fixcategories">
          Fix categories
        </a>,
      ] as const;
    case "data-check-items":
      if (check.items?.some((item) => item.kind !== "transfer-pair")) {
        return [
          "Records to review",
          "Open each group to compare the entries.",
          <a key="records" className="route-link" href="#/fixcategories">
            Review records
          </a>,
        ] as const;
      }
      return [
        "Transfers to review",
        "Review each transfer separately. Transactions in the same account group may be unrelated.",
        <a key="pairs" className="route-link" href="#/fixcategories?group=transfers-to-check">
          Review transfers
        </a>,
      ] as const;
    case "reminders-sync":
      return [
        "Reminders and Calendar",
        "Cashcast checks sync automatically. The latest sync is unverified.",
        <ReportButton key="sync" onClick={open}>
          Sync status
        </ReportButton>,
      ] as const;
    case "card-sign":
      return [
        "Card balances",
        "Cashcast checks statements, credits and scheduled payments automatically. Some card evidence is missing.",
        <ReportButton key="cards" onClick={open}>
          Card evidence
        </ReportButton>,
      ] as const;
    default:
      return [
        check.label,
        check.why || check.value,
        check.link?.match(/^\/?#\//) ? (
          <a key="open" className="route-link" href={check.link}>
            Open review
          </a>
        ) : null,
      ] as const;
  }
}

export function AccountChecks({ status, onAutomatic }: { status: SyncStatus; onAutomatic: () => void }) {
  const open = status.checks.filter((c) => c.state !== "pass");
  const passed = status.checks.filter((c) => c.state === "pass");
  return (
    <div className="account-checks">
      <h3>Account checks</h3>
      {open.map((c) => {
        const [label, explanation, action] = destination(c, onAutomatic);
        return (
          <section key={c.id}>
            <div>
              <strong>{label}</strong>
              {/^\d+$/.test(c.value) && <span> · {c.value}</span>}
              <p className="muted">{explanation}</p>
              {!!c.items?.length && (
                <details>
                  <summary>View individual items</summary>
                  {c.items.map((item) => (
                    <p key={item.id}>
                      {item.link?.match(/^\/?#\/fixcategories\?/) ? <a href={item.link}>{item.title}</a> : item.title}
                    </p>
                  ))}
                </details>
              )}
            </div>
            {action}
          </section>
        );
      })}
      {!!passed.length && (
        <details>
          <summary>{passed.length} passed</summary>
          {passed.map((c) => (
            <p key={c.id}>{c.label}</p>
          ))}
        </details>
      )}
    </div>
  );
}
