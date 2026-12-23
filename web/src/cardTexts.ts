import type { FixRows } from "./types";

/** The card fields the engine sends as an index into `card_texts`. */
const SHARED = ["title", "sentence", "reason", "added_by", "text_words"] as const;

/** Puts each shared card text and choice back where its index is. */
export function unshareCards(report: FixRows): FixRows {
  const list = report.card_texts;
  if (!list) return report;
  const at = (v: unknown) => (typeof v === "number" ? list[v] : v);
  const rows = report.rows.map((r) => {
    const card = r.story?.card as Record<string, unknown> | undefined;
    if (!r.story || !card) return r;
    const full: Record<string, unknown> = { partners: [], text_words: null, ...card };
    for (const key of SHARED) full[key] = at(full[key]);
    const choices = (card.choices as unknown[]).map(at) as { label: string }[];
    full.choices = choices;
    full.recommendation = choices[0]?.label ?? "";
    return { ...r, story: { ...r.story, card: full } };
  });
  return { ...report, rows: rows as FixRows["rows"] };
}
