import { useCallback, useEffect, useRef, useState } from "react";
import { EXAM, GUIDE_URL, OFFICE_CHECKED, QUESTIONS, TOPICS, type Topic, changes } from "../citizenship/questions";

/**
 * Citizenship test practice: a timed mock test, practice by topic, and a list of missed questions.
 * Public study facts only. It reads no paperwork data and sends nothing anywhere.
 * Browser-page scope: missed question numbers and mock scores live in this browser's localStorage.
 */

const MISSED_KEY = "cashcast-citizenship-missed";
const HISTORY_KEY = "cashcast-citizenship-history";

interface Item {
  q: number;
  options: string[];
  right: string;
  pick: string | null;
}
interface Run {
  mode: "exam" | "practice";
  items: Item[];
  at: number;
  ends: number;
  /** Set when the timer ended the mock test. */
  timedOut?: boolean;
}
interface Score {
  right: number;
  of: number;
  day: string;
}

export function shuffle<T>(list: readonly T[], random = Math.random): T[] {
  const a = list.slice();
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

/** One question ready to show: true or false keeps its order, other answers are shuffled. */
export function makeItem(q: number, random = Math.random): Item {
  const answers = QUESTIONS[q][2];
  const tf = answers.length === 2 && answers.includes("True") && answers.includes("False");
  return { q, options: tf ? ["True", "False"] : shuffle(answers, random), right: answers[0], pick: null };
}

/** A mock test: EXAM.questions different questions from all topics. */
export function examQuestions(random = Math.random): number[] {
  return shuffle(
    QUESTIONS.map((_, i) => i),
    random,
  ).slice(0, EXAM.questions);
}

export const topicQuestions = (t: Topic) => QUESTIONS.flatMap((q, i) => (q[0] === t ? [i] : []));
export const scoreOf = (items: Item[]) => items.filter((x) => x.pick === x.right).length;
export const passed = (right: number) => right >= EXAM.pass;

/** A saved list, or [] when storage is blocked or holds something else. */
function load(key: string): unknown[] {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(key) ?? "[]");
    return Array.isArray(v) ? v : [];
  } catch {
    return [];
  }
}
const isScore = (x: unknown): x is Score =>
  typeof x === "object" && x !== null && typeof (x as Score).right === "number" && typeof (x as Score).of === "number";
function save(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Private window or blocked storage: practice still works, it only forgets.
  }
}

const clock = (ms: number) => {
  const s = Math.max(0, Math.ceil(ms / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};

export function CitizenshipTest({ now = () => Date.now() }: { now?: () => number }) {
  const [run, setRun] = useState<Run | null>(null);
  const [done, setDone] = useState<Run | null>(null);
  const [missed, setMissed] = useState<number[]>(() =>
    load(MISSED_KEY).filter(
      (i): i is number => Number.isInteger(i) && (i as number) >= 0 && (i as number) < QUESTIONS.length,
    ),
  );
  const [history, setHistory] = useState<Score[]>(() => load(HISTORY_KEY).filter(isScore));
  const [left, setLeft] = useState(0);

  const remember = useCallback((items: Item[]) => {
    setMissed((old) => {
      const set = new Set(old);
      for (const x of items) {
        if (x.pick === null) continue;
        if (x.pick === x.right) set.delete(x.q);
        else set.add(x.q);
      }
      const next = [...set];
      save(MISSED_KEY, next);
      return next;
    });
  }, []);

  const finish = useCallback(
    (r: Run) => {
      if (r.mode === "exam") {
        remember(r.items.map((x) => (x.pick === null ? { ...x, pick: "" } : x)));
        const day = new Date(now()).toLocaleDateString("en-CA", { weekday: "short", month: "short", day: "numeric" });
        setHistory((old) => {
          const next = [...old, { right: scoreOf(r.items), of: r.items.length, day }].slice(-20);
          save(HISTORY_KEY, next);
          return next;
        });
      }
      setRun(null);
      setDone(r);
      document.querySelector("main")?.scrollIntoView?.();
    },
    [now, remember],
  );

  useEffect(() => {
    if (run?.mode !== "exam") return;
    const tick = () => {
      const ms = run.ends - now();
      setLeft(ms);
      if (ms <= 0) finish({ ...run, timedOut: true });
    };
    tick();
    const id = setInterval(tick, 1000);
    return () => clearInterval(id);
  }, [run, now, finish]);

  const start = (mode: Run["mode"], ids: number[]) => {
    setDone(null);
    setLeft(EXAM.minutes * 60_000);
    setRun({
      mode,
      items: ids.map((q) => makeItem(q)),
      at: 0,
      ends: mode === "exam" ? now() + EXAM.minutes * 60_000 : 0,
    });
  };

  if (run) return <Asking run={run} left={left} setRun={setRun} finish={finish} remember={remember} />;
  if (done) return <Result run={done} home={() => setDone(null)} />;

  const last = history.slice(-5).reverse();
  return (
    <section className="cz">
      <h2>Citizenship test</h2>
      <p className="lead">
        The real test has {EXAM.questions} questions in {EXAM.minutes} minutes, multiple choice or true or false. You
        pass with {EXAM.pass} right. Practice here with {QUESTIONS.length} questions from the official guide.
      </p>

      <div className="panel">
        <h3>Mock test</h3>
        <p className="muted">
          {EXAM.questions} random questions with a {EXAM.minutes}-minute timer. Answers show at the end, like the real
          test.
        </p>
        <button type="button" className="cat-btn primary cz-btn" onClick={() => start("exam", examQuestions())}>
          Start a mock test
        </button>
      </div>

      <div className="panel">
        <h3>Practice one topic</h3>
        <p className="muted">You see the right answer and the reason after each question.</p>
        <div className="cz-topics">
          {(Object.keys(TOPICS) as Topic[]).map((t) => (
            <button
              type="button"
              key={t}
              className="cat-btn cz-btn"
              onClick={() => start("practice", shuffle(topicQuestions(t)))}
            >
              {TOPICS[t]} <span className="muted">({topicQuestions(t).length})</span>
            </button>
          ))}
        </div>
      </div>

      <div className="panel">
        <h3>Questions you missed</h3>
        <p className="muted">
          {missed.length
            ? `${missed.length} to repeat. A question leaves this list when you get it right.`
            : "None yet. Missed questions collect here."}
        </p>
        {missed.length > 0 && (
          <button type="button" className="cat-btn cz-btn" onClick={() => start("practice", shuffle(missed))}>
            Repeat missed questions
          </button>
        )}
      </div>

      {last.length > 0 && (
        <div className="panel">
          <h3>Your last mock tests</h3>
          <ul className="cz-list">
            {last.map((h, i) => (
              <li key={`${h.day}-${i}`}>
                <span className={passed(h.right) ? "pos" : "neg"}>
                  {h.right} of {h.of}, {passed(h.right) ? "pass" : "not yet"}
                </span>{" "}
                <span className="muted">{h.day}</span>
              </li>
            ))}
          </ul>
        </div>
      )}

      <div className="panel">
        <h3>Before the real test</h3>
        <ul className="cz-list">
          <li>
            Read the official guide,{" "}
            <a href={GUIDE_URL} target="_blank" rel="noopener noreferrer">
              Discover Canada
            </a>
            . Every real question comes from it. These practice questions are not the official ones.
          </li>
          <li>
            The guide is from 2012. For “Who holds office now”, answer with today’s facts. That topic was checked on{" "}
            {OFFICE_CHECKED}. Check it again in the week of your test.
          </li>
          <li>
            Learn the names of your own Member of Parliament and your MPP. Find them by postal code on{" "}
            <a href="https://www.ourcommons.ca/members/en" target="_blank" rel="noopener noreferrer">
              ourcommons.ca
            </a>{" "}
            and{" "}
            <a href="https://www.ola.org/en/members/current" target="_blank" rel="noopener noreferrer">
              ola.org
            </a>
            .
          </li>
        </ul>
      </div>
    </section>
  );
}

function Asking({
  run,
  left,
  setRun,
  finish,
  remember,
}: {
  run: Run;
  left: number;
  setRun: (r: Run | null) => void;
  finish: (r: Run) => void;
  remember: (items: Item[]) => void;
}) {
  const exam = run.mode === "exam";
  const it = run.items[run.at];
  const q = QUESTIONS[it.q];
  const shown = !exam && it.pick !== null;
  const lastOne = run.at + 1 === run.items.length;
  const answered = run.items.filter((x) => x.pick !== null).length;
  const heading = useRef<HTMLHeadingElement>(null);
  const next = useRef<HTMLButtonElement>(null);
  // A new question moves focus to it; a shown answer moves focus to Next (the options turn disabled).
  // biome-ignore lint/correctness/useExhaustiveDependencies: run.at is the trigger
  useEffect(() => heading.current?.focus(), [run.at]);
  useEffect(() => {
    if (shown) next.current?.focus();
  }, [shown]);

  const pick = (o: string) => {
    if (shown) return;
    const items = run.items.map((x, i) => (i === run.at ? { ...x, pick: o } : x));
    if (!exam) remember([items[run.at]]);
    setRun({ ...run, items });
  };
  const go = (at: number) => setRun({ ...run, at });

  return (
    <section className="cz">
      <h2>{exam ? "Mock test" : TOPICS[q[0]]}</h2>
      <div className="cz-row">
        <span className="muted">
          Question {run.at + 1} of {run.items.length}
        </span>
        {exam && (
          <span className="cz-timer num" role="timer" aria-label="Time left">
            {clock(left)} left
          </span>
        )}
      </div>
      <progress className="cz-bar" aria-label="Answered" max={run.items.length} value={answered} />

      <div className="panel">
        <h3 ref={heading} tabIndex={-1}>
          {q[1]}
        </h3>
        {changes(q) && (
          <p className="muted">
            This fact changes. It was checked on {OFFICE_CHECKED}. Check it again in the week of your test.
          </p>
        )}
        <div className="cz-options">
          {it.options.map((o) => {
            const state = shown
              ? o === it.right
                ? " right"
                : o === it.pick
                  ? " wrong"
                  : ""
              : o === it.pick
                ? " picked"
                : "";
            return (
              <button
                type="button"
                key={o}
                className={`cz-option${state}`}
                aria-pressed={o === it.pick}
                disabled={shown}
                onClick={() => pick(o)}
              >
                {o}
                {shown && o === it.right ? " ✓" : ""}
                {shown && o === it.pick && o !== it.right ? " ✗" : ""}
              </button>
            );
          })}
        </div>
        {/* Always in the page, so screen readers announce the result when it fills (WCAG 4.1.3). */}
        <div aria-live="polite">
          {shown && (
            <p className="cz-why">
              <b>{it.pick === it.right ? "Right." : "Not right."}</b> {q[3]}
            </p>
          )}
        </div>
      </div>

      <div className="cz-row">
        <button type="button" className="cat-btn cz-btn" onClick={() => setRun(null)}>
          {exam ? "Stop the test" : "Back to start"}
        </button>
        {exam && run.at > 0 && (
          <button type="button" className="cat-btn cz-btn" onClick={() => go(run.at - 1)}>
            Back
          </button>
        )}
        <button
          ref={next}
          type="button"
          className="cat-btn primary cz-btn"
          disabled={it.pick === null}
          onClick={() => (lastOne ? finish(run) : go(run.at + 1))}
        >
          {lastOne ? (exam ? "Finish and see the score" : "Finish") : "Next"}
        </button>
      </div>
    </section>
  );
}

function Result({ run, home }: { run: Run; home: () => void }) {
  const exam = run.mode === "exam";
  const right = scoreOf(run.items);
  const ok = exam ? passed(right) : right === run.items.length;
  const wrong = run.items.filter((x) => x.pick !== x.right);
  return (
    <section className="cz">
      <h2>{exam ? (ok ? "You passed this mock test" : "Not a pass yet") : "Topic done"}</h2>
      {run.timedOut && <output className="banner">Time is up. Questions you did not answer count as wrong.</output>}
      <div className="panel">
        <p className={`cz-score num ${ok ? "pos" : "neg"}`}>
          {right} of {run.items.length}
        </p>
        <p className="muted">
          {exam ? `The pass mark is ${EXAM.pass} of ${EXAM.questions}.` : "Missed questions are saved to repeat."}
        </p>
      </div>
      {wrong.length > 0 && (
        <div className="panel">
          <h3>Review ({wrong.length})</h3>
          {wrong.map((x) => {
            const q = QUESTIONS[x.q];
            return (
              <div key={x.q} className="cz-review">
                <p>
                  <b>{q[1]}</b>
                </p>
                <p className="neg">Your answer: {x.pick || "none"}</p>
                <p className="pos">Right answer: {x.right}</p>
                <p className="cz-why">{q[3]}</p>
              </div>
            );
          })}
        </div>
      )}
      <button type="button" className="cat-btn primary cz-btn" onClick={home}>
        Back to start
      </button>
    </section>
  );
}
