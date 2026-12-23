import { describe, expect, it } from "vitest";
import { unshareCards } from "../cardTexts";
import type { FixRows } from "../types";

describe("unshareCards", () => {
  it("puts the shared texts and choices back on every row", () => {
    const card = { kind: "unknown", confidence: "not-sure", title: 0, sentence: 1, reason: 2, added_by: 3 };
    const report = {
      card_texts: ["Title CANARY", "Sentence", "Reason", "Typed", { action: "leave", label: "Leave", effect: "None." }],
      rows: [
        { pk: 1, story: { card: { ...card, choices: [4] } } },
        { pk: 2, story: { card: { ...card, choices: [4] } } },
      ],
    } as unknown as FixRows;
    const rows = unshareCards(report).rows;
    expect(rows[1]?.story?.card).toMatchObject({
      title: "Title CANARY",
      sentence: "Sentence",
      reason: "Reason",
      added_by: "Typed",
      text_words: null,
      partners: [],
      choices: [{ action: "leave", label: "Leave", effect: "None." }],
      recommendation: "Leave",
    });
    expect(rows[0]?.story?.card?.choices).toEqual(rows[1]?.story?.card?.choices);
  });
});
