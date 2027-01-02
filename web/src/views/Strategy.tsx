import { useRef } from "react";
import { LoadLine, reading, useRead } from "../LoadStatus";
import { fetchStrategy, fetchStrategyKept } from "../api";
import { dateLabel } from "../format";
import { Markdown } from "../markdown";
import type { StrategyReport } from "../types";
import { StaleNote, staleState } from "./StaleNote";
import { clock, useLocalDay } from "./Weekly";
import { Block, ReportButton, SectionNav, usePrintOpen } from "./reportParts";
import { sessionMarkdown } from "./sessionMarkdown";
import { Calendar, InvestmentWarnings, VerifiedAccounts, verified } from "./weekly/data/InvestingSection";
import { Fold, KeptAt } from "./weekly/data/parts";
import { ActionsList } from "./weekly/top/ActionsList";

export interface StrategyApi {
  load: (user: string, signal?: AbortSignal, refresh?: boolean) => Promise<StrategyReport>;
  /** The engine's kept copy of the last good report, shown before the first read ends. */
  kept?: typeof fetchStrategyKept;
}

const realApi: StrategyApi = { load: fetchStrategy, kept: fetchStrategyKept };

/** The strategy report: the strategy sections and the saved investment plan, with every warning kept visible. */
export function Strategy({ user, api = realApi }: { user: string; api?: StrategyApi }) {
  const today = useLocalDay();
  const force = useRef(false);
  const read = useRead(
    `strategy|${user}`,
    async (signal) => {
      const refresh = force.current || undefined;
      force.current = false;
      const report = await api.load(user, signal, refresh);
      if (report.user?.name !== user) throw new Error("The report does not match the selected person.");
      return report;
    },
    { route: "/api/strategy", version: today },
  );
  const keptRead = useRead(`strategy-kept|${user}`, async (signal) => (api.kept ? api.kept(user, signal) : null));
  const kept = keptRead.data?.report.user?.name === user ? keptRead.data : undefined;
  const busy = reading(read);
  const data = read.data ?? kept?.report;
  const stamp = read.data ? read.data.readAt : kept?.kept.readAt;
  const readAt = stamp ? new Date(stamp) : read.readAt;
  const reload = () => {
    force.current = true;
    read.reload();
  };
  const stale = !!data && (!read.data || !!read.error || busy);
  const current = data?.today === today && data.actions.asOf === today && !data.actions.stale;
  const ready =
    current &&
    !data.holds.length &&
    data.fiveDay.allVerified &&
    data.fiveDay.rows.length > 0 &&
    data.fiveDay.rows.every((r) => verified(r, today));
  // An earlier read, or one of another day, dates its accounts and actions.
  const listedAt = readAt && (stale || data?.today !== today) ? clock(readAt.toISOString()) : null;
  // Steps from an earlier read are never worded as what to do now.
  const decideTitle = stale && readAt ? `Listed at ${clock(readAt.toISOString())}` : "What to do";
  usePrintOpen(".forecast-strategy details:not([open])");

  const nav = [
    { id: "evidence", label: "Account checks", shortcut: true },
    { id: "decide", label: ready ? decideTitle : "On hold", shortcut: true },
    ...(data?.saved ? [{ id: "plan", label: "Saved plan", shortcut: true }] : []),
    ...(data?.sections ?? []).map((s) => ({
      id: s.id,
      label: s.id === "reserve" ? "Reserve" : s.title,
      shortcut: s.id === "reserve",
    })),
  ];
  return (
    <section className="report forecast-strategy" aria-labelledby="forecast-strategy">
      <div className="page-head">
        <h2 id="forecast-strategy" tabIndex={-1}>
          Investment strategy
        </h2>
        {data && (
          <div className="report-tools">
            <ReportButton onClick={reload}>Read again</ReportButton>
            <ReportButton onClick={() => window.print()}>Print or save as PDF</ReportButton>
          </div>
        )}
      </div>
      <LoadLine
        read={{ ...read, data, readAt, loading: busy && !data, refreshing: busy && !!data, reload }}
        what="Reading the strategy report"
        failed="Could not read the strategy report."
        minHeight={data ? "0" : "16rem"}
      />
      {stale && <StaleNote readAt={readAt} state={staleState(false, !!read.error, busy)} />}
      <KeptAt.Provider value={listedAt}>
        {data && (
          <>
            <SectionNav items={nav} />
            <Block id="evidence" title="Account evidence (five-day check)">
              <InvestmentWarnings data={data} />
              {!data.saved && (
                <p className="banner" role="note">
                  No saved investment plan yet. Ask Claude to run <code>bin/cashcast invest-plan</code>.
                </p>
              )}
              <VerifiedAccounts data={data} />
            </Block>
            <Block id="decide" title={ready ? decideTitle : "Decisions on hold"}>
              {ready ? (
                <>
                  <ActionsList block={data.actions} />
                  <h4>Dated steps</h4>
                  <Calendar steps={data.calendar} today={data.today} />
                </>
              ) : (
                <p className="banner" role="note">
                  {current
                    ? "Resolve the holds and account checks above before investing."
                    : "Today’s decisions are missing or out of date."}{" "}
                  <a className="route-link" href="#/weekly">
                    Review weekly checks
                  </a>
                </p>
              )}
              <a className="route-link" href="#/forecast">
                Check the forecast
              </a>
            </Block>
            {data.saved && (
              <Block id="plan" title={`Investment plan, saved ${dateLabel(data.saved.savedOn)}`}>
                <p className="banner" role="note">
                  Check the forecast limit and current holds before using this saved plan.
                </p>
                <StrategyMarkdown text={data.saved.markdown} />
              </Block>
            )}
            {data.sections.map((s) => (
              <Block key={s.id} id={s.id} title={s.title}>
                {s.id === "invest_plan" && (
                  <p className="banner" role="note">
                    These comparisons use the reserve surplus. Check the forecast limit and current holds before you
                    act.
                  </p>
                )}
                <StrategyMarkdown text={sessionMarkdown(s.id, s.markdown, data.headline, false)} />
                {s.id === "review" && (
                  <a className="route-link" href="#/review">
                    Open monthly review
                  </a>
                )}
              </Block>
            ))}
          </>
        )}
      </KeptAt.Provider>
    </section>
  );
}

/** Match only the known reference blocks. Never fold the surrounding warnings or decisions. */
const REFERENCE = new RegExp(
  `(${[
    /^- \*\*Evidence:\*\*(?:\n {2}- `[^`\n]+` [^\n]+)+/,
    /^<details><summary>Each source<\/summary>\s*(?:\|[^\n]+\n)+\s*<\/details>/,
    /^\| # \| Move \|[^\n]+(?:\n\|[^\n]+)+/,
    /^\*\*Where each asset goes:\*\*(?:\n- [^\n]+)+/,
  ]
    .map((pattern) => pattern.source)
    .join("|")})`,
  "gm",
);

function StrategyMarkdown({ text }: { text: string }) {
  const parts = text.replace(/^## [^\n]*\n?/, "").split(REFERENCE);
  return parts.map((part, index) => {
    if (!part.trim()) return null;
    // These are fixed slices of one report. Different moves can cite the same source.
    const key = `${index}-${part.slice(0, 32)}`;
    if (index % 2 === 0) return <Markdown key={key} text={part} />;
    if (part.startsWith("|"))
      return (
        <Fold key={key} summary="Compare investment moves">
          <Markdown text={part} />
        </Fold>
      );
    if (part.startsWith("**"))
      return (
        <Fold key={key} summary="Where each asset goes">
          <Markdown text={part.slice(part.indexOf("\n") + 1)} />
        </Fold>
      );
    const table = part.startsWith("<details>");
    const body = table ? part.slice(part.indexOf("|"), part.lastIndexOf("|") + 1) : part.slice(part.indexOf("\n") + 1);
    return (
      <Fold
        key={key}
        summary={table ? "Sources of the net total" : `Sources and assumptions (${body.split("\n").length})`}
      >
        <Markdown text={body} />
      </Fold>
    );
  });
}
