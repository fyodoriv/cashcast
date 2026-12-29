import { investmentLimit } from "../format";
import type { Plan } from "../types";

// The reserve calculation runs before the forecast. Its surplus includes money
// needed in later months. Use the engine's final limit everywhere we show it.
export function sessionMarkdown(id: string, text: string, headline?: Plan["headline"], previous = false) {
  if (id === "review") {
    return text
      .replace(
        "Import: add last month's exports to your inbox, run `bin/cashcast import`.",
        "Import: check last month’s exports in Bank sync. Resolve missing dates and gaps before relying on totals.",
      )
      .replace("Statements: every card", "Statements: Check that every card")
      .replace("; top accounts back up to their keep amounts.", ". Review weekly payments before moving money.")
      .replace("Bank minimums: no monthly fee", "Bank minimums: Check that no monthly fee")
      .replace(
        "invest cash above the reserve, in the account order of your strategy.",
        "check the forecast limit and investment holds before considering a transfer.",
      );
  }
  if (id === "invest_plan" || id === "forecast") {
    // Both saved sections can repeat the estimate made before the forecast cap.
    // The live header supplies today's limit. Keep the reasons and comparisons.
    const reference = text
      .replace(
        /; if it is for a first home, put up to (\$[\d,.]+) of it in your FHSA/g,
        ". For a first home, the model assumes up to $1 in an FHSA",
      )
      .replace(
        /^- \*\*Do:\*\* Move (\$[\d,]+) above your reserve to /gm,
        "- **Comparison only:** The model uses $1 above the reserve before future costs. It compares moving that amount to ",
      )
      .replace(/^- \*\*Can invest today: \$[\d,.]+\*\*, the cash above your floor plus your margin\.$/m, "")
      .replace(/^- \*\*Can invest today: unknown\.\*\* /m, "- ")
      .replace(
        /^\*\*Answer: do move 1\.\*\* .*?\*Not personal advice: you decide\.\*$/m,
        "**Compare the ranked options below.** Check the current limit and holds first.",
      );
    return headline?.investNote || headline?.investToday == null || headline?.canInvest == null
      ? reference.replace(
          /^- \*\*Forecast to invest by ([^:]+): \$[\d,.]+\*\*, only if the forecast income arrives\./m,
          "- **Forecast to invest by $1: unknown.**",
        )
      : reference;
  }
  if (id !== "reserve") return text;
  const value = headline?.investNote ? "unknown" : investmentLimit(headline?.investToday);
  const limit = previous
    ? `**Previous cash limit: ${value}.** Wait for a successful refresh before acting.`
    : `**Cash limit today: ${value}.** ${headline?.investNote || "Check the dated evidence and any holds before acting."}`;
  const body = text
    .replace("- Invest anything above **", "- Cash threshold: **")
    .replace(/^(\- Cash now: .*? → \*\*.*?) can be invested\*\*/m, "$1 above the threshold before the forecast**")
    .replace(
      /^- (The forecast keeps .*? for later months that dip): invest (.*?) now\.$/m,
      value === "unknown" ? "- $1. The current limit is unknown." : "- $1.",
    );
  const title = body.match(/^## [^\n]*\n/)?.[0] ?? "";
  return `${title}\n${limit}\n\n${body.slice(title.length)}`;
}
