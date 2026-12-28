import { LoadLine, reading, useRead } from "../LoadStatus";
import { fetchStrategy } from "../api";
import { dateLabel } from "../format";
import { Markdown } from "../markdown";
import type { StrategyReport } from "../types";
import { Block, ReportButton, SectionNav, usePrintOpen } from "./reportParts";
import { sessionMarkdown } from "./sessionMarkdown";
import { Calendar, InvestmentWarnings, VerifiedAccounts } from "./weekly/data/InvestingSection";
import { Fold } from "./weekly/data/parts";
import { ActionsList } from "./weekly/top/ActionsList";

export interface StrategyApi {
  load: (user: string, signal?: AbortSignal) => Promise<StrategyReport>;
}

const realApi: StrategyApi = { load: fetchStrategy };

/** The strategy report: the strategy sections and the saved investment plan, with every warning kept visible. */
export function Strategy({ user, api = realApi }: { user: string; api?: StrategyApi }) {
  const read = useRead(`strategy|${user}`, (signal) => api.load(user, signal), { route: "/api/strategy" });
  const data = read.data;
  const busy = reading(read);
  const previous = read.refreshing || Boolean(read.error);
  usePrintOpen();

  const nav = [
    { id: "evidence", label: "Account checks", shortcut: true },
    { id: "decide", label: "What to do", shortcut: true },
    ...(data?.saved ? [{ id: "plan", label: "Saved plan", shortcut: true }] : []),
    ...(data?.sections ?? []).map((s) => ({
      id: s.id,
      label: s.id === "reserve" ? "Reserve" : s.title,
      shortcut: s.id === "reserve",
    })),
  ];
  return (
    <section className="report">
      <div className="page-head">
        <h2>Strategy report</h2>
        <p className="lead">Check holds before choosing a step.</p>
        <div className="report-tools">
          <ReportButton onClick={read.reload} busy={busy}>
            {busy ? "Reading…" : "Read again"}
          </ReportButton>
          <ReportButton onClick={() => window.print()}>Print or save as PDF</ReportButton>
        </div>
      </div>
      <LoadLine
        read={read}
        what="Reading the strategy report"
        failed="Could not read the strategy report."
        minHeight="16rem"
      />
      {data && (
        <>
          {previous && (
            <p className="banner" role="alert">
              {read.refreshing ? "Reading the strategy again." : "The strategy did not refresh."} Evidence and actions
              may be out of date. Wait for a successful read before acting.
            </p>
          )}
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
          <Block id="decide" title={previous ? "Previous actions. Wait for a successful refresh." : "What to do"}>
            <ActionsList block={data.actions} />
            <h4>Dated steps</h4>
            <Calendar steps={data.calendar} today={data.today} />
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
              <StrategyMarkdown text={sessionMarkdown(s.id, s.markdown, data.headline, previous)} />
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
