import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { fetchProgress } from "./api";

/**
 * One shared loading status for every read and every action in the web app.
 *
 *   under 0.3 s  nothing, so a fast read does not flicker
 *   loading      what is being read, in a placeholder the size of the content
 *   over 3 s     also the seconds so far, and the engine's real step if it reports one
 *   over 20 s    also "This is slower than usual", and Cancel
 *   refreshing   the old content stays: "Read at 18:05, refreshing…"
 *   failed       one plain sentence, Try again, the old content kept and dated
 *   empty        "nothing here yet": never a spinner and never an error
 *
 * Nothing here is invented: a step shows only when `/api/progress` reports it.
 */

export const QUIET_MS = 300;
export const SECONDS_MS = 3000;
export const SLOW_MS = 20000;
const POLL_MS = 1500;

export interface Step {
  step: number;
  of: number;
  label: string;
}

export interface Read<T> {
  data: T | undefined;
  /** First read for this subject, no content yet. */
  loading: boolean;
  /** A later read while the old content stays. */
  refreshing: boolean;
  error: string;
  readAt: Date | undefined;
  /** 0 quiet, 1 loading, 2 over 3 s, 3 over 20 s. */
  phase: 0 | 1 | 2 | 3;
  seconds: number;
  step: Step | undefined;
  reload: () => void;
  cancel: () => void;
}

export interface ReadOptions {
  /** A route in the engine's progress table, such as "/api/weekly". */
  route?: string;
  /** For tests. */
  progress?: (route: string, signal: AbortSignal) => Promise<Step | undefined>;
  /** A new version reads again for the same subject: the old content stays. */
  version?: string;
}

const STOPPED = "You stopped this read.";
const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * Runs `load` for `key` (a person, a week). A new key drops the old content, aborts the old
 * read and ignores its late answer. `reload` and a new `version` keep the content while
 * it reads again, and so does a failed read.
 * A view that unmounts stops its timers and its request.
 */
export function useRead<T>(
  key: string,
  load: (signal: AbortSignal) => Promise<T>,
  { route, progress = fetchProgress, version = "" }: ReadOptions = {},
): Read<T> {
  const loadRef = useRef(load);
  loadRef.current = load;
  const [nonce, setNonce] = useState(0);
  const [s, setS] = useState<{ key: string; data?: T; readAt?: Date; error: string; busy: boolean }>({
    key,
    error: "",
    busy: true,
  });
  const [phase, setPhase] = useState<0 | 1 | 2 | 3>(0);
  const [seconds, setSeconds] = useState(0);
  const [step, setStep] = useState<Step | undefined>();
  const ctl = useRef<AbortController | null>(null);

  // biome-ignore lint/correctness/useExhaustiveDependencies: key, version and nonce start a read
  useEffect(() => {
    const c = new AbortController();
    ctl.current = c;
    let live = true;
    setS((p) => (p.key === key ? { ...p, busy: true, error: "" } : { key, busy: true, error: "" }));
    // Cancel settles the read here, so it works even when the loader ignores its signal.
    c.signal.addEventListener("abort", () => {
      if (live) setS((p) => ({ ...(p.key === key ? p : { key }), busy: false, error: STOPPED }));
    });
    loadRef.current(c.signal).then(
      (data) => live && setS({ key, data, readAt: new Date(), busy: false, error: "" }),
      (e) =>
        live &&
        setS((p) => ({
          ...(p.key === key ? p : { key }),
          busy: false,
          error: c.signal.aborted ? STOPPED : message(e),
        })),
    );
    return () => {
      live = false;
      c.abort();
    };
  }, [key, version, nonce]);

  const mine = s.key === key;
  const busy = !mine || s.busy;

  // The thresholds. Timers run only while a read runs, and stop when the view goes.
  // biome-ignore lint/correctness/useExhaustiveDependencies: nonce restarts the clock on a retry
  useEffect(() => {
    setPhase(0);
    setSeconds(0);
    setStep(undefined);
    if (!busy) return;
    const t0 = Date.now();
    const timers = [
      setTimeout(() => setPhase(1), QUIET_MS),
      setTimeout(() => setPhase(2), SECONDS_MS),
      setTimeout(() => setPhase(3), SLOW_MS),
    ];
    const tick = setInterval(() => setSeconds(Math.floor((Date.now() - t0) / 1000)), 1000);
    return () => {
      for (const t of timers) clearTimeout(t);
      clearInterval(tick);
    };
  }, [busy, key, nonce]);

  // The engine's own step, asked for only after 3 s and only for a tracked route.
  useEffect(() => {
    if (!route || !busy || phase < 2) return;
    const c = new AbortController();
    const ask = () =>
      progress(route, c.signal).then(
        (p) => !c.signal.aborted && setStep(p),
        () => undefined,
      );
    ask();
    const id = setInterval(ask, POLL_MS);
    return () => {
      c.abort();
      clearInterval(id);
    };
  }, [route, busy, phase, progress]);

  const data = mine ? s.data : undefined;
  return {
    data,
    loading: busy && data === undefined,
    refreshing: busy && data !== undefined,
    error: mine && !s.busy ? s.error : "",
    readAt: mine ? s.readAt : undefined,
    phase,
    seconds,
    step,
    reload: useCallback(() => setNonce((n) => n + 1), []),
    cancel: useCallback(() => ctl.current?.abort(), []),
  };
}

const clock = (d: Date) => d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });

/** The words in the status region. They change at the thresholds only, never every second. */
function words<T>(read: Read<T>, what: string, failed: string): string {
  if (read.error) {
    return `${failed}${read.data !== undefined && read.readAt ? ` Showing what was read at ${clock(read.readAt)}.` : ""}`;
  }
  if (read.phase === 0) return "";
  const base = read.refreshing && read.readAt ? `Read at ${clock(read.readAt)}, refreshing…` : `${what}…`;
  const step = read.phase >= 2 && read.step ? ` ${stepText(read.step)}.` : "";
  const slow = read.phase >= 3 ? " This is slower than usual." : "";
  return `${base}${step}${slow}`;
}

export const stepText = (s: Step) => `${s.of > 0 ? `Step ${s.step} of ${s.of}` : `Step ${s.step}`}: ${s.label}`;

export interface LineProps<T> {
  read: Read<T>;
  /** What is being read, in plain words: "Reading your MoneyWiz rows". */
  what: string;
  /** One plain sentence for a failure: "Could not read your MoneyWiz rows." */
  failed: string;
  /** Height of the placeholder, so nothing jumps when the content arrives. */
  minHeight?: string;
  /** False when the read can not stop (a write). Default true. */
  cancellable?: boolean;
}

/** The status of one read: its words, seconds, Cancel, Try again and the placeholder. */
export function LoadLine<T>({ read, what, failed, minHeight = "8rem", cancellable = true }: LineProps<T>) {
  const busy = read.loading || read.refreshing;
  const text = words(read, what, failed);
  return (
    <div className="load-area" aria-busy={busy}>
      <div className="load-status" data-state={read.error ? "failed" : busy ? "busy" : "idle"}>
        <output className="load-words">{text}</output>
        {busy && read.phase >= 2 && (
          <span className="load-seconds muted" aria-hidden="true">
            {read.seconds} s
          </span>
        )}
        {busy && read.phase >= 3 && cancellable && (
          <button type="button" className="load-btn" onClick={read.cancel}>
            Cancel
          </button>
        )}
        {read.error && (
          <>
            <span className="load-detail muted">{read.error}</span>
            <button type="button" className="load-btn" onClick={read.reload}>
              Try again
            </button>
          </>
        )}
      </div>
      {read.loading && read.phase >= 1 && <div className="load-skeleton" style={{ minHeight }} aria-hidden="true" />}
      {read.loading && read.phase === 0 && <div style={{ minHeight }} aria-hidden="true" />}
    </div>
  );
}

export interface LoadAreaProps<T> extends LineProps<T> {
  /** The content, drawn once there is data. */
  children: (data: T) => ReactNode;
  /** True when the data holds nothing to show: draws `empty` instead of children. */
  isEmpty?: (data: T) => boolean;
  /** The "nothing here yet" sentence. */
  empty?: ReactNode;
}

/** Every state of one read: the line above, the content (or the empty sentence) below. */
export function LoadArea<T>({ children, isEmpty, empty = "Nothing here yet.", ...line }: LoadAreaProps<T>) {
  const { read } = line;
  return (
    <>
      <LoadLine {...line} />
      {read.data !== undefined &&
        (isEmpty?.(read.data) ? <p className="muted load-empty">{empty}</p> : children(read.data))}
    </>
  );
}

/** A reload that keeps the old content: for the "Read again" button. */
export const reading = (r: Read<unknown>) => r.loading || r.refreshing;

/** A command that exits non-zero failed: throw so a task says so. Set the output first, so it stays visible. */
export function failIfExit(r: { exit: number }): void {
  if (r.exit !== 0) throw new Error(`The command failed (exit ${r.exit}). See the output below.`);
}

export interface Task {
  busy: boolean;
  /** "Done: ..." after a run, until the next one starts. */
  done: string;
  error: string;
  run: (work: () => Promise<unknown>, doneText: string) => Promise<boolean>;
  clear: () => void;
}

/** One action: blocks a second click while it runs, and says when it is done or failed. */
export function useTask(): Task {
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState("");
  const [error, setError] = useState("");
  const running = useRef(false);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  const run = useCallback(async (work: () => Promise<unknown>, doneText: string) => {
    if (running.current) return false;
    running.current = true;
    setBusy(true);
    setDone("");
    setError("");
    try {
      await work();
      if (alive.current) setDone(doneText);
      return true;
    } catch (e) {
      if (alive.current) setError(message(e));
      return false;
    } finally {
      running.current = false;
      if (alive.current) setBusy(false);
    }
  }, []);
  const clear = useCallback(() => {
    setDone("");
    setError("");
  }, []);
  return { busy, done, error, run, clear };
}

/** A button that starts work: its own busy state, no double click. */
export function TaskButton({
  task,
  onClick,
  children,
  busyText,
  className = "report-btn",
  disabled,
}: {
  task: Task;
  onClick: () => void;
  children: ReactNode;
  busyText: string;
  className?: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      className={className}
      aria-busy={task.busy}
      disabled={disabled || task.busy}
      onClick={() => {
        if (!task.busy) onClick();
      }}
    >
      {task.busy ? busyText : children}
    </button>
  );
}

/** The one status line of a task: says when it is done, or what failed. */
export function TaskNote({ task }: { task: Task }) {
  return (
    <output className="load-words task-note">
      {task.error ? `Failed: ${task.error}` : task.busy ? "" : task.done}
    </output>
  );
}
