import { useEffect, useId, useState } from "react";
import { ReportButton } from "./reportParts";
import "./sessionTimeline.css";

const states = {
  running: "In progress",
  done: "Done",
  input: "Needs input",
  remaining: "Remaining",
  blocked: "On hold",
};

export interface SessionStep {
  label: string;
  state: keyof typeof states;
  hint?: string;
  href?: string;
  onOpen?: () => void;
}

function Elapsed() {
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    const start = Date.now();
    const tick = setInterval(() => setSeconds(Math.floor((Date.now() - start) / 1000)), 1000);
    return () => clearInterval(tick);
  }, []);
  return seconds ? <span aria-hidden="true">{seconds} s</span> : null;
}

export function SessionTimeline({ label, detail, steps }: { label: string; detail?: string; steps: SessionStep[] }) {
  const heading = useId();
  const active = steps.some((step) => step.state === "running");
  return (
    <section className="panel session-timeline" aria-labelledby={heading}>
      <h3 id={heading}>{label}</h3>
      {detail && !active && <p aria-live="polite">{detail}</p>}
      <ol>
        {steps.map(({ label, state, hint, href, onOpen }) => (
          <li key={label} data-state={state} aria-busy={state === "running"}>
            <div>
              {state === "running" ? (
                <>
                  <strong>{label}</strong>
                  <span className="muted" aria-live="polite">
                    {detail}
                  </span>
                </>
              ) : href ? (
                <a className="route-link" href={href}>
                  {label}
                </a>
              ) : onOpen ? (
                <ReportButton onClick={onOpen}>{label}</ReportButton>
              ) : (
                <strong>{label}</strong>
              )}
              {hint && <span className="muted">{hint}</span>}
            </div>
            {state === "running" ? (
              <span className="session-active">
                <span className="report-spin" aria-hidden="true" />
                {states.running}
                <Elapsed />
              </span>
            ) : state === "input" && href ? (
              <a className="route-link" href={href} aria-label={`Needs input for ${label}`}>
                {states.input}
              </a>
            ) : state === "input" && onOpen ? (
              <button type="button" className="report-btn" onClick={onOpen} aria-label={`Needs input for ${label}`}>
                {states.input}
              </button>
            ) : (
              <span>{state === "input" ? states.blocked : states[state]}</span>
            )}
          </li>
        ))}
      </ol>
    </section>
  );
}
