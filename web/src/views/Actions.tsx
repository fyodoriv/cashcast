import { useState } from "react";
import { LoadArea, TaskButton, TaskNote, failIfExit, useRead, useTask } from "../LoadStatus";
import { fetchActions, runAction } from "../api";
import { Markdown } from "../markdown";
import type { Action, ActionArg, ActionResult } from "../types";

export interface ActionsApi {
  list: (signal?: AbortSignal) => Promise<Action[]>;
  run: (
    user: string,
    name: string,
    values: Record<string, string | boolean>,
    confirm: boolean,
  ) => Promise<ActionResult>;
}

const realApi: ActionsApi = { list: fetchActions, run: runAction };

function Field({ arg, value, set }: { arg: ActionArg; value: string | boolean; set: (v: string | boolean) => void }) {
  const label = `${arg.name.replace(/_/g, " ")}${arg.required ? "" : " (optional)"}`;
  if (arg.kind === "flag") {
    return (
      <label className="action-field">
        <input type="checkbox" checked={value === true} onChange={(e) => set(e.target.checked)} /> {label}
        {arg.help && <span className="muted"> ({arg.help})</span>}
      </label>
    );
  }
  if (arg.kind === "choice" && arg.choices) {
    return (
      <label className="action-field">
        {label}{" "}
        <select aria-label={arg.name} value={String(value)} onChange={(e) => set(e.target.value)}>
          {!arg.required && <option value="">none</option>}
          {arg.choices.map((c) => (
            <option key={c} value={c}>
              {c}
            </option>
          ))}
        </select>
      </label>
    );
  }
  return (
    <label className="action-field">
      {label}{" "}
      <input
        aria-label={arg.name}
        type={arg.kind === "int" ? "number" : "text"}
        value={String(value)}
        placeholder={arg.help}
        onChange={(e) => set(e.target.value)}
      />
    </label>
  );
}

function initial(a: Action): Record<string, string | boolean> {
  return Object.fromEntries(
    a.args.map((x) => [
      x.name,
      x.kind === "flag" ? false : x.default != null ? String(x.default) : x.required && x.choices ? x.choices[0] : "",
    ]),
  );
}

/** Show `backtick` spans from engine text as code, not raw backticks. */
function ticks(text: string) {
  return text.split(/`([^`]+)`/).map((part, i) => (i % 2 ? <code key={`${i}-${part}`}>{part}</code> : part));
}

/** One action: a form generated from its CLI arguments, or the reason it runs in a terminal only. */
function ActionCard({ action, user, api }: { action: Action; user: string; api: ActionsApi }) {
  const [values, setValues] = useState(() => initial(action));
  const [confirmed, setConfirmed] = useState(false);
  const [result, setResult] = useState<ActionResult | null>(null);
  const task = useTask();
  if (action.terminal_only) {
    return (
      <li className="action">
        <strong>{action.name}</strong>: {ticks(action.help.replace(/ \(also: [^)]*\)/, ""))}
        <p className="muted">
          Terminal only: {ticks(action.terminal_only)}.
          {/* Name the command once: skip it when the reason already shows a command. */}
          {!action.terminal_only.includes("`") && (
            <>
              {" "}
              Run <code>{action.command}</code>
            </>
          )}
        </p>
      </li>
    );
  }
  const choice = String(values.action ?? "");
  const terminalChoice = action.terminal_only_choices[choice];
  const needsConfirm =
    action.confirm ?? action.confirm_choices[choice] ?? (values.yes === true ? "changes something hard to undo" : null);
  const go = async () => {
    await task.run(async () => {
      const r = await api.run(user, action.name, values, confirmed);
      setResult(r);
      failIfExit(r);
    }, `${action.name} finished.`);
    setConfirmed(false); // a yes covers one run only
  };
  return (
    <li className="action">
      <strong>{action.name}</strong>: {ticks(action.help.replace(/ \(also: [^)]*\)/, ""))}
      <div className="action-form">
        {action.args.map((a) => (
          <Field
            key={a.name}
            arg={a}
            value={values[a.name]}
            set={(v) => {
              setValues({ ...values, [a.name]: v });
              if (a.name === "action") setConfirmed(false); // a yes covers one choice only
            }}
          />
        ))}
        {terminalChoice ? (
          <p className="muted">
            {choice} runs in a terminal only: {ticks(terminalChoice)}.
            {!terminalChoice.includes("`") && (
              <>
                {" "}
                Run <code>{`${action.command} ${choice}`}</code>
              </>
            )}
          </p>
        ) : (
          <>
            {needsConfirm && (
              <label className="action-field">
                <input type="checkbox" checked={confirmed} onChange={(e) => setConfirmed(e.target.checked)} /> Yes, this{" "}
                {needsConfirm}
              </label>
            )}
            <TaskButton
              task={task}
              className="primary"
              disabled={!!needsConfirm && !confirmed}
              busyText="Running…"
              onClick={go}
            >
              {`Run ${action.name}`}
            </TaskButton>
            <TaskNote task={task} />
          </>
        )}
      </div>
      {result && (
        <div className="action-output" aria-label={`${action.name} output`}>
          <code className="muted">{`$ ${result.argv.join(" ")}  (exit ${result.exit})`}</code>
          <div className="md">
            <Markdown text={result.output} />
          </div>
        </div>
      )}
    </li>
  );
}

const REVIEW_COMMANDS = new Set([
  "weekly",
  "review",
  "import",
  "moneywiz",
  "status",
  "forecast",
  "strategy",
  "invest-plan",
  "budget",
  "holdings",
]);

/** Every CLI command, runnable here; the same list agents read with `bin/cashcast actions`. */
export function Actions({ user, api = realApi }: { user: string; api?: ActionsApi }) {
  const [review, setReview] = useState(false);
  const [filter, setFilter] = useState("");
  const read = useRead("actions", (signal) => api.list(signal));
  const shown = (read.data ?? [])
    .filter((a) => !review || REVIEW_COMMANDS.has(a.name))
    .filter((a) => `${a.name} ${a.help}`.toLowerCase().includes(filter.toLowerCase()))
    // Actions with a form come first; terminal-only ones go last.
    .sort((a, b) => Number(Boolean(a.terminal_only)) - Number(Boolean(b.terminal_only)));
  return (
    <section>
      <h2>Actions</h2>
      <p>
        Every <code>bin/cashcast</code> command, with a form. Agents read the same list with{" "}
        <code>bin/cashcast actions</code>. Money is never moved here: those steps stay in your reminders.
      </p>
      <div className="review-links">
        <button type="button" className="cat-btn" aria-pressed={!review} onClick={() => setReview(false)}>
          All commands
        </button>
        <button type="button" className="cat-btn" aria-pressed={review} onClick={() => setReview(true)}>
          Review commands
        </button>
      </div>
      <input
        className="actions-filter"
        aria-label="filter actions"
        placeholder="Find a command by name or purpose"
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
      />
      <LoadArea
        isEmpty={(list) => list.length === 0}
        empty="There are no actions yet."
        read={read}
        what="Reading the list of actions"
        failed="Could not read the list of actions."
        minHeight="12rem"
      >
        {() =>
          shown.length === 0 ? (
            <output>No matching commands. Try a different name or filter.</output>
          ) : (
            <ul className="actions">
              {shown.map((a) => (
                <ActionCard key={a.name} action={a} user={user} api={api} />
              ))}
            </ul>
          )
        }
      </LoadArea>
    </section>
  );
}
