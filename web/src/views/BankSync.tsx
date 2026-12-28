import { useState } from "react";
import "./corrections.css";
import { LoadLine, TaskNote, failIfExit, useRead, useTask } from "../LoadStatus";
import { TableWrap } from "../TableWrap";
import { fetchBankSync, runAction } from "../api";
import type { ActionResult, BankSync as BankSyncData, SyncAccount } from "../types";

export interface BankSyncApi {
  load: (user: string, signal?: AbortSignal) => Promise<BankSyncData>;
  run: (
    user: string,
    name: string,
    values: Record<string, string | boolean>,
    confirm: boolean,
  ) => Promise<ActionResult>;
}

const realApi: BankSyncApi = { load: fetchBankSync, run: runAction };

/** An export older than this many days asks for a fresh download. */
export const STALE_DAYS = 7;
export const MONTHLY_STALE_DAYS = 35;

const isOld = (a: SyncAccount) => a.daysOld !== null && a.daysOld > (a.monthly ? MONTHLY_STALE_DAYS : STALE_DAYS);
const ageWarning = (a: SyncAccount) =>
  a.daysOld === null ? "Export age unknown" : isOld(a) ? `Export ${a.daysOld} days old` : null;
const SHOW = 5;
// "-12.34" from the engine reads as "-$12.34".
const cash = (s: string) => {
  if (s.includes("$")) return s;
  return s.startsWith("-") ? `-$${s.slice(1)}` : `$${s}`;
};

const day = (iso: string | null) =>
  iso
    ? new Date(`${iso}T12:00:00`).toLocaleDateString("en-CA", { weekday: "short", month: "short", day: "numeric" })
    : "unknown date";

/** What one account needs from the owner now, in plain words. */
export function accountState(a: SyncAccount): { label: string; tone: "ok" | "warn" | "accent" | "muted" } {
  if (a.held) return { label: "Held", tone: "warn" };
  if (a.conflicts > 0) return { label: `${a.conflicts} to pick`, tone: "warn" };
  const age = ageWarning(a);
  if (age) return { label: age, tone: "warn" };
  if (a.add.length > 0) return { label: `${a.add.length} to add`, tone: "accent" };
  if (a.fix.length > 0)
    return { label: a.fix.length === 1 ? "1 amount differs" : `${a.fix.length} amounts differ`, tone: "accent" };
  return { label: "Up to date", tone: "ok" };
}

/** Bank rows per ledger status, in plain words. */
const STATUS_WORDS: Record<string, string> = {
  matched: "in MoneyWiz",
  fix: "amount differs",
  add: "to add",
  sent: "sent",
  conflict: "to pick",
  held: "held",
};

export function ledgerLine(a: SyncAccount): string | null {
  if (!a.ledger) return null;
  const parts = Object.entries(a.ledger.statuses)
    .filter(([, n]) => n > 0)
    .map(([s, n]) => `${n} ${STATUS_WORDS[s] ?? s}`);
  return `Last checked ${day(a.ledger.lastChecked)} · ${parts.join(" · ")}`;
}

function OnlyInMoneywiz({ a }: { a: SyncAccount }) {
  const rows = a.onlyInMoneywizRows ?? [];
  if (rows.length === 0) return null;
  return (
    <details>
      <summary>{rows.length === 1 ? "1 MoneyWiz row has" : `${rows.length} MoneyWiz rows have`} no bank row</summary>
      <TableWrap>
        <table aria-label={`MoneyWiz rows with no bank row in ${a.moneywiz}`}>
          <thead>
            <tr>
              <th scope="col">Date</th>
              <th scope="col">MoneyWiz text</th>
              <th scope="col" className="num">
                Amount
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r, i) => (
              <tr key={`${r.date}-${i}`}>
                <td>{day(r.date)}</td>
                <td>{r.text || <span className="muted">no text</span>}</td>
                <td className="num">{cash(r.amount)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </TableWrap>
    </details>
  );
}

function Rows({ a }: { a: SyncAccount }) {
  const [all, setAll] = useState(false);
  if (a.add.length === 0) return null;
  const rows = all ? a.add : a.add.slice(0, SHOW);
  return (
    <TableWrap>
      <table aria-label={`rows to add to ${a.moneywiz}`}>
        <thead>
          <tr>
            <th scope="col">Date</th>
            <th scope="col">Bank text</th>
            <th scope="col">Category</th>
            <th scope="col" className="num">
              Amount
            </th>
          </tr>
        </thead>
        <tbody>
          {rows.map((r, i) => (
            <tr key={`${r.date}-${r.text}-${i}`}>
              <td>{day(r.date)}</td>
              <td>{r.text}</td>
              <td>{r.category ? r.category.split("/").join(" > ") : <span className="muted">none</span>}</td>
              <td className="num">{cash(r.amount)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {a.add.length > SHOW && (
        <button type="button" className="cat-btn" onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show ${a.add.length - SHOW} more`}
        </button>
      )}
    </TableWrap>
  );
}

/** Banks and cards into MoneyWiz: fresh exports, a preview of every row, then one confirmed send. */
export function BankSync({
  user,
  api = realApi,
  onChanged,
}: { user: string; api?: BankSyncApi; onChanged?: () => void }) {
  const read = useRead(`banksync|${user}`, (signal) => api.load(user, signal), { route: "/api/moneywiz-sync" });
  const data = read.data;
  const task = useTask();
  const [result, setResult] = useState<ActionResult | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [yes, setYes] = useState(false);
  const [busy, setBusy] = useState("");

  const act = async (
    label: string,
    done: string,
    name: string,
    values: Record<string, string | boolean>,
    confirm = false,
  ) => {
    setBusy(label);
    setResult(null);
    await task.run(async () => {
      const r = await api.run(user, name, values, confirm);
      setResult(r);
      failIfExit(r);
      read.reload();
      if (values.action === "sync") onChanged?.();
    }, `${done} is done.`);
    setBusy("");
    setConfirming(false);
    setYes(false);
  };

  const line = (
    <LoadLine
      read={read}
      what="Reading your MoneyWiz accounts and the bank exports"
      failed="Could not read the bank sync."
      minHeight="14rem"
    />
  );
  if (!data) {
    return (
      <section>
        <h2>Bank sync</h2>
        {line}
      </section>
    );
  }
  if (data.error) {
    return (
      <section>
        <h2>Bank sync</h2>
        <p role="alert">MoneyWiz is not ready: {data.error}</p>
        <p className="muted">
          Set it up with <code>connectors/playbooks/moneywiz.md</code>, then reload this page.
        </p>
      </section>
    );
  }

  const toAdd = data.accounts.reduce((n, a) => n + a.add.length, 0);
  const differ = data.accounts.reduce((n, a) => n + a.fix.length, 0);
  const conflicts = data.accounts.reduce((n, a) => n + a.conflicts, 0);
  const stale = data.accounts.filter(isOld);
  const undated = data.accounts.filter((a) => a.daysOld === null);
  const gaps = data.coverage.accounts.filter((a) => a.gap);
  const nothing = data.links.toSend === 0;
  const holds = data.accounts.filter((a) => a.held);

  return (
    <section className="banksync">
      <header className="page-head">
        <h2>Bank sync</h2>
        <p className="lead">Compare bank exports with MoneyWiz before you send changes.</p>
      </header>
      {line}
      <TaskNote task={task} />

      <dl className="correction-metrics">
        <div>
          <dt>Covered in the past year</dt>
          <dd>{data.coverage.percent === null ? "Unknown" : `${data.coverage.percent}%`}</dd>
        </div>
        <div>
          <dt>Rows to add</dt>
          <dd>{toAdd}</dd>
        </div>
        <div>
          <dt>Amounts differ</dt>
          <dd>{differ}</dd>
        </div>
        <div>
          <dt>To pick by hand</dt>
          <dd>{conflicts}</dd>
        </div>
      </dl>

      {holds.length > 0 && (
        <p className="correction-risk">On hold: {holds.map((a) => a.moneywiz).join(", ")}. Check the reasons below.</p>
      )}

      <ol className="sync-steps">
        <li className="panel">
          <h3>1. Check exports</h3>
          {data.accounts.length === 0 ? (
            <p>No MoneyWiz account follows an export yet.</p>
          ) : stale.length === 0 && undated.length === 0 ? (
            <p>
              Linked exports are within {STALE_DAYS} days
              {data.accounts.some((a) => a.monthly) && ` (${MONTHLY_STALE_DAYS} days for monthly exports)`}.
            </p>
          ) : (
            <>
              {stale.length > 0 && <p>Download a fresh export for {stale.map((a) => a.export).join(", ")}.</p>}
              {undated.length > 0 && <p>Check the export date for {undated.map((a) => a.export).join(", ")}.</p>}
              {!busy && !confirming && (
                <a className="route-link" href="#/services">
                  See download steps
                </a>
              )}
            </>
          )}
          <button
            type="button"
            className="cat-btn primary"
            disabled={busy !== ""}
            aria-busy={busy === "collect"}
            onClick={() => act("collect", "Collecting the exports", "fetch", { action: "collect" })}
          >
            {busy === "collect" ? "Collecting…" : "Collect exports from Downloads"}
          </button>
        </li>

        <li className="panel">
          <h3>2. Check what changes</h3>
          {data.accounts.length === 0 && <p className="muted">Link an export to compare transactions.</p>}
          {data.accounts.map((a) => {
            const s = accountState(a);
            const age = ageWarning(a);
            return (
              <article key={a.moneywiz} className="sync-account" aria-label={a.moneywiz}>
                <header>
                  <strong>{a.moneywiz}</strong> <span className="muted">from {a.export}</span>{" "}
                  <span className={`chip cat-${s.tone}`}>{s.label}</span>
                  {a.held && a.conflicts > 0 && <span className="chip cat-warn">{a.conflicts} to pick</span>}
                  {age && age !== s.label && <span className="chip cat-warn">{age}</span>}
                </header>
                {a.held && (
                  <p role="note" className="correction-risk">
                    {a.held}. Nothing is sent for this account.
                  </p>
                )}
                <p>{a.balance}</p>
                <p className="muted">
                  {day(a.from)} to {day(a.to)}. MoneyWiz has {a.matched} of {a.bankRows} bank rows.
                </p>
                {ledgerLine(a) && <p className="muted">{ledgerLine(a)}</p>}
                {(a.reconcile ?? 0) > 0 && (
                  <p className="muted">
                    {a.reconcile} reconciliation {a.reconcile === 1 ? "row gets" : "rows get"} an offset when the
                    corresponding bank rows arrive.
                  </p>
                )}
                {(a.standIn ?? 0) > 0 && (
                  <p className="muted">
                    {a.standIn} {a.standIn === 1 ? "row" : "rows"} with no bank row {a.standIn === 1 ? "gets" : "get"}{" "}
                    an offset to avoid counting the new bank rows twice.
                  </p>
                )}
                {a.fix.length > 0 && (
                  <p>
                    {a.fix.length === 1 ? "1 amount differs" : `${a.fix.length} amounts differ`} from the bank.{" "}
                    {data.mode === "list"
                      ? "Check your fix list."
                      : a.held
                        ? "Corrections are on hold."
                        : "Sync corrects the difference with the memo “cashcast fix”."}
                  </p>
                )}
                <Rows a={a} />
                <OnlyInMoneywiz a={a} />
                <button
                  type="button"
                  className="cat-btn"
                  disabled={busy !== ""}
                  aria-busy={busy === `resync-${a.moneywiz}`}
                  onClick={() =>
                    act(`resync-${a.moneywiz}`, `Checking ${a.moneywiz} again`, "moneywiz", {
                      action: "resync",
                      account: a.moneywiz,
                    })
                  }
                >
                  {busy === `resync-${a.moneywiz}` ? "Asking…" : "Check this account again"}
                </button>
              </article>
            );
          })}
          {data.untouched.length > 0 && <p className="muted">You record these by hand: {data.untouched.join(", ")}.</p>}
        </li>

        <li className="panel">
          <h3>3. Send to MoneyWiz</h3>
          {nothing ? (
            <p>No changes are ready to send.</p>
          ) : (
            <p>
              {data.links.toSend === 1 ? "1 change is" : `${data.links.toSend} changes are`} ready. MoneyWiz opens in
              the background and saves each one.
            </p>
          )}
          {data.links.waiting > 0 && (
            <p className="muted">{data.links.waiting} sent today. Sync retries tomorrow if they are missing.</p>
          )}
          {(data.links.held ?? 0) > 0 && (
            <p className="muted">
              {data.links.held} {data.links.held === 1 ? "change is" : "changes are"} on hold and will stay out of this
              sync.
            </p>
          )}
          {data.links.gone > 0 && (
            <p className="muted">{data.links.gone} previously sent but now missing from MoneyWiz. Sync skips them.</p>
          )}
          {!nothing && !confirming && (
            <button
              type="button"
              className="cat-btn primary"
              disabled={busy !== ""}
              onClick={() => setConfirming(true)}
            >
              Send to MoneyWiz
            </button>
          )}
          {!nothing && confirming && (
            <fieldset className="cat-confirm" aria-label="confirm send">
              <p>
                This sends {data.links.toSend} {data.links.toSend === 1 ? "change" : "changes"} to MoneyWiz. To undo,
                delete the entries in MoneyWiz.
              </p>
              <label className="cat-check">
                <input type="checkbox" checked={yes} onChange={(e) => setYes(e.target.checked)} /> Yes, add them to
                MoneyWiz
              </label>
              <button
                type="button"
                className="cat-btn primary"
                disabled={!yes || busy !== ""}
                aria-busy={busy === "send"}
                onClick={() => act("send", "Sending to MoneyWiz", "moneywiz", { action: "sync" }, true)}
              >
                {busy === "send" ? "Sending…" : "Send now"}
              </button>
              <button
                type="button"
                className="cat-btn"
                disabled={!!busy}
                onClick={() => {
                  setYes(false);
                  setConfirming(false);
                }}
              >
                Cancel
              </button>
            </fieldset>
          )}
        </li>
      </ol>

      {(data.runs ?? []).length > 0 && (
        <details className="panel">
          <summary>Sync history</summary>
          <TableWrap>
            <table aria-label="sync history">
              <thead>
                <tr>
                  <th scope="col">When</th>
                  <th scope="col">Kind</th>
                  <th scope="col" className="num">
                    Sent
                  </th>
                  <th scope="col" className="num">
                    Held accounts
                  </th>
                </tr>
              </thead>
              <tbody>
                {(data.runs ?? []).map((r) => (
                  <tr key={r.at + String(r.apply)}>
                    <td>
                      {day(r.at.slice(0, 10))} {r.at.slice(11)}
                    </td>
                    <td>{r.apply ? "Sync" : "Check"}</td>
                    <td className="num">{r.sent}</td>
                    <td className="num">{r.held}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </TableWrap>
        </details>
      )}
      {(data.recheck ?? []).length > 0 && (
        <p className="muted">
          The next sync checks again:{" "}
          {(data.recheck ?? [])
            .map(
              (w) =>
                `${w.account ?? "every account"} ${w.from ? day(w.from) : "start"} to ${w.to ? day(w.to) : "today"}`,
            )
            .join(", ")}
          .
        </p>
      )}

      {result && (
        <pre className="action-output" aria-label="last result">
          {result.output}
        </pre>
      )}

      {(data.coverage.suggestions.length > 0 || data.unlinkedExports.length > 0 || gaps.length > 0) && (
        <div className="panel">
          <h3>Accounts that do not sync yet</h3>
          {data.coverage.suggestions.length > 0 && (
            <>
              <p>Add these links under [moneywiz.accounts] in your cashcast.toml:</p>
              <pre>{data.coverage.suggestions.map((s) => `"${s.moneywiz}" = "${s.export}"`).join("\n")}</pre>
            </>
          )}
          {data.unlinkedExports.length > 0 && (
            <p>Exports with no MoneyWiz account: {data.unlinkedExports.join(", ")}.</p>
          )}
          {gaps.length > 0 && (
            <ul>
              {gaps.map((g) => (
                <li key={g.name}>
                  {g.name}: {g.gap}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
    </section>
  );
}
