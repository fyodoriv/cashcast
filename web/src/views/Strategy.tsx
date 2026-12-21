import { useEffect, useState } from "react";
import { fetchStrategy } from "../api";
import { dayLabel } from "../format";
import { Markdown } from "../markdown";
import type { StrategyReport } from "../types";
import { ActionsTable, Block, Calendar, FiveDayTable, ReportButton, SectionNav } from "./reportParts";

export interface StrategyApi {
  load: (user: string) => Promise<StrategyReport>;
}

const realApi: StrategyApi = { load: fetchStrategy };

/** The strategy report: the strategy sections and the saved investment plan, with every warning kept visible. */
export function Strategy({ user, api = realApi }: { user: string; api?: StrategyApi }) {
  const [data, setData] = useState<StrategyReport | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [tick, setTick] = useState(0);

  // biome-ignore lint/correctness/useExhaustiveDependencies: tick re-runs the read on "Read again"
  useEffect(() => {
    let live = true;
    setBusy(true);
    api
      .load(user)
      .then((d) => {
        if (!live) return;
        setData(d);
        setError("");
      })
      .catch((e: Error) => live && setError(e.message))
      .finally(() => live && setBusy(false));
    return () => {
      live = false;
    };
  }, [user, api, tick]);

  const nav = [
    { id: "decide", label: "What to do" },
    { id: "evidence", label: "Account evidence" },
    ...(data?.saved ? [{ id: "plan", label: "Investment plan" }] : []),
    ...(data?.sections ?? []).map((s) => ({ id: s.id, label: s.title })),
  ];
  return (
    <section className="report">
      <div className="page-head">
        <h2>Strategy report</h2>
        <p className="lead">The strategy sections and your saved investment plan. Nothing leaves this computer.</p>
        <div className="report-tools">
          <ReportButton onClick={() => setTick(tick + 1)} busy={busy}>
            {busy ? "Reading…" : "Read again"}
          </ReportButton>
          <ReportButton onClick={() => window.print()}>Print or save as PDF</ReportButton>
        </div>
      </div>
      {error && (
        <p className="banner" role="alert">
          {error}
        </p>
      )}
      {!data && !error && <p className="muted">Reading the strategy…</p>}
      {data && (
        <>
          <SectionNav items={nav} />
          <Block id="decide" title="What to do">
            <ActionsTable block={data.actions} />
            {data.holds.map((h) => (
              <p key={`${h.title}-${h.text}`} className="banner" role="note">
                {h.title && <b>{h.title}. </b>}
                {h.text}
              </p>
            ))}
            <h4>Dated steps</h4>
            <Calendar steps={data.calendar} />
          </Block>
          <Block id="evidence" title="Account evidence (five-day check)">
            <FiveDayTable rows={data.fiveDay.rows} />
          </Block>
          {data.saved ? (
            <Block id="plan" title={`Investment plan, saved ${dayLabel(data.saved.savedOn)}`}>
              <Markdown text={data.saved.markdown} skipTitle lift={0} />
            </Block>
          ) : (
            <p className="banner" role="note">
              No saved investment plan yet. Ask Claude to run <code>bin/cashcast invest-plan</code>.
            </p>
          )}
          {data.sections.map((s) => (
            <Block key={s.id} id={s.id} title={s.title}>
              <Markdown text={s.markdown} skipTitle lift={0} />
            </Block>
          ))}
        </>
      )}
    </section>
  );
}
