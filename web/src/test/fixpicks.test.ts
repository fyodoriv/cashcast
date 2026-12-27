import { beforeEach, describe, expect, it } from "vitest";
import type { FixRow } from "../types";
import { forgetPicks, restorePicks, savePicks } from "../views/fixPicks";

const r = (pk: number, over: Partial<FixRow> = {}): FixRow => ({
  pk,
  gid: `g${pk}`,
  entity: "DepositTransaction",
  day: "2026-03-01",
  account: "Acct CANARY",
  text: "Shop CANARY",
  memo: "",
  cents: 1000,
  currency: "CAD",
  category: "",
  category_kind: null,
  suggested: null,
  why: null,
  group: "uncategorized",
  ...over,
});

describe("picks kept on this computer", () => {
  beforeEach(() => localStorage.clear());

  it("requires a new decision when merchant evidence changes and never saves the name", () => {
    const row = r(1, { text: "Purchase", merchant: "CANARY SHOP" });
    savePicks("alex", [row], { "1": { kind: "leave", reason: "leave as is" } });
    expect(JSON.stringify(localStorage)).not.toContain("CANARY SHOP");
    expect(restorePicks("alex", [row]).restored).toBe(1);
    expect(restorePicks("alex", [{ ...row, merchant: "OTHER SHOP" }]).dropped).toBe(1);
  });

  it("restores a pick for the same row and counts nothing as dropped", () => {
    const rows = [r(1), r(2)];
    savePicks("alex", rows, {
      "1": { kind: "set", category: "Food/Coffee" },
      "2": { kind: "leave", reason: "leave as is" },
    });
    const got = restorePicks("alex", rows);
    expect(got.decisions).toEqual({
      "1": { kind: "set", category: "Food/Coffee" },
      "2": { kind: "leave", reason: "leave as is" },
    });
    expect(got.restored).toBe(2);
    expect(got.dropped).toBe(0);
  });

  it("drops a pick when the row changed or left the list, and counts it", () => {
    savePicks("alex", [r(1), r(2), r(3)], {
      "1": { kind: "set", category: "A" },
      "2": { kind: "set", category: "B" },
      "3": { kind: "set", category: "C" },
    });
    const now = [r(1), r(2, { cents: 2500 })];
    const got = restorePicks("alex", now);
    expect(Object.keys(got.decisions)).toEqual(["1"]);
    expect(got.restored).toBe(1);
    expect(got.dropped).toBe(2);
  });

  it("follows a row by its id when the row number changes", () => {
    savePicks("alex", [r(1)], { "1": { kind: "set", category: "A" } });
    const got = restorePicks("alex", [r(9, { gid: "g1" })]);
    expect(got.decisions).toEqual({ "9": { kind: "set", category: "A" } });
  });

  it("keeps each person's picks apart", () => {
    savePicks("alex", [r(1)], { "1": { kind: "set", category: "A" } });
    expect(restorePicks("sam", [r(1)]).restored).toBe(0);
  });

  it("keeps a linked pair together and drops both when one end is gone", () => {
    const rows = [r(1, { cents: 500 }), r(2, { cents: -500, account: "Acct B" })];
    savePicks("alex", rows, {
      "1": { kind: "transfer", account: "Acct B", other_gid: "g2", pair: 2 },
      "2": { kind: "transfer", account: "Acct CANARY", partner: true, pair: 1 },
    });
    const both = restorePicks("alex", [
      r(5, { gid: "g1", cents: 500 }),
      r(6, { gid: "g2", cents: -500, account: "Acct B" }),
    ]);
    expect(both.decisions["5"]).toMatchObject({ kind: "transfer", pair: 6 });
    expect(both.decisions["6"]).toMatchObject({ kind: "transfer", partner: true, pair: 5 });
    const one = restorePicks("alex", [rows[0]]);
    expect(one.decisions).toEqual({});
    expect(one.dropped).toBe(2);
  });

  it("stores no row text, only what is needed to match, and forgets on request", () => {
    savePicks("alex", [r(1)], { "1": { kind: "set", category: "A" } });
    const raw = Object.entries(localStorage)
      .map(([, v]) => v)
      .join("");
    expect(raw).not.toContain("CANARY");
    forgetPicks("alex");
    expect(restorePicks("alex", [r(1)]).restored).toBe(0);
  });

  it("ignores damaged storage", () => {
    localStorage.setItem("cashcast-fix-picks:alex", "{not json");
    expect(restorePicks("alex", [r(1)])).toEqual({ decisions: {}, restored: 0, dropped: 0 });
  });
});

describe("a restored delete or move pick is checked again", () => {
  beforeEach(() => localStorage.clear());
  const card = (choices: object[]) => ({ story: { card: { choices } } }) as unknown as Partial<FixRow>;
  const del = { action: "delete", label: "d", effect: "e", other_gid: "g9" };
  const move = { action: "relink", label: "m", effect: "e", other_gid: "o1", false_gid: "f1" };

  it("keeps a delete only while the row still offers it for the same kept row", () => {
    savePicks("alex", [r(1)], { "1": { kind: "delete", copy_of: "g9" } });
    expect(restorePicks("alex", [r(1, card([del]))]).restored).toBe(1);
    expect(restorePicks("alex", [r(1, card([]))])).toEqual({ decisions: {}, restored: 0, dropped: 1 });
    expect(restorePicks("alex", [r(1, card([{ ...del, other_gid: "g8" }]))]).dropped).toBe(1);
  });

  it("keeps a moved link only while the row still offers the same move", () => {
    savePicks("alex", [r(1)], { "1": { kind: "transfer", account: "Acct B", other_gid: "o1", false_gid: "f1" } });
    expect(restorePicks("alex", [r(1, card([move]))]).restored).toBe(1);
    expect(restorePicks("alex", [r(1, card([]))])).toEqual({ decisions: {}, restored: 0, dropped: 1 });
    expect(restorePicks("alex", [r(1, card([{ ...move, false_gid: "f2" }]))]).dropped).toBe(1);
  });
});
