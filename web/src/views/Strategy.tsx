import { LoadLine, reading, useRead } from "../LoadStatus";
import { fetchStrategy } from "../api";
import { dateLabel } from "../format";
import { Markdown } from "../markdown";
import type { StrategyReport } from "../types";
import { useLocalDay } from "./Weekly";
import { Block, ReportButton, SectionNav, usePrintOpen } from "./reportParts";
import { sessionMarkdown } from "./sessionMarkdown";
import { Calendar, InvestmentWarnings, VerifiedAccounts, verified } from "./weekly/data/InvestingSection";
import { Fold } from "./weekly/data/parts";
import { ActionsList } from "./weekly/top/ActionsList";

export interface StrategyApi {
  load: (user: string, signal?: AbortSignal) => Promise<StrategyReport>;
}

const realApi: StrategyApi = { load: fetchStrategy };

/** The strategy report: the strategy sections and the saved investment plan, with every warning kept visible. */
export function Strategy({ user, api = realApi }: { user: string; api?: StrategyApi }) {
  const today = useLocalDay();
  const read = useRead(
    `strategy|${user}|${today}`,
    async (signal) => {
      const report = await api.load(user, signal);
      if (report.user?.name !== user) throw new Error("The report does not match the selected person.");
      return report;
    },
    { route: "/api/strategy" },
  );
  const busy = reading(read);
  const data = busy || read.error ? undefined : read.data;
  const current = data?.today === today && data.actions.asOf === today && !data.actions.stale;
  const ready =
    current &&
    !data.holds.length &&
    data.fiveDay.allVerified &&
    data.fiveDay.rows.length > 0 &&
    data.fiveDay.rows.every((r) => verified(r, today));
  usePrintOpen(".forecast-strategy details:not([open])");

  const nav = [
    { id: "evidence", label: "Account checks", shortcut: true },
    { id: "decide", label: ready ? "What to do" : "On hold", shortcut: true },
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
            <ReportButton onClick={read.reload}>Read again</ReportButton>
            <ReportButton onClick={() => window.print()}>Print or save as PDF</ReportButton>
          </div>
        )}
      </div>
      <LoadLine
        read={{ ...read, data, loading: busy, refreshing: false }}
        what="Reading the strategy report"
        failed="Could not read the strategy report."
        minHeight="16rem"
      />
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
          <Block id="decide" title={ready ? "What to do" : "Decisions on hold"}>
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
                  These comparisons use the reserve surplus. Check the forecast limit and current holds before you act.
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
