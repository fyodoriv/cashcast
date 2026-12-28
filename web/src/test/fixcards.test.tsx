import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { FixChoice, FixRows, FixStageRequest, MoneyWizCategories } from "../types";
import { matchingEntries } from "../views/FixCards";
import { FixCategories, type FixCategoriesApi, moveMate } from "../views/FixCategories";
import { CANARY, cardData } from "./fixCardsFixture";

beforeEach(() => localStorage.clear());
afterEach(cleanup);

let view: ReturnType<typeof render>;

function setup(data: FixRows = cardData, over: Partial<FixCategoriesApi> = {}) {
  const staged: FixStageRequest[] = [];
  const api: FixCategoriesApi = {
    load: async () => data,
    categories: async () =>
      ({
        categories: [
          { path: "Food/Groceries", kind: "expense" },
          { path: "Pay/Salary", kind: "income" },
        ],
      }) as unknown as MoneyWizCategories,
    transfers: async () => ({ pairs: [] }),
    stage: async (_u, req) => {
      staged.push(req);
      return { edits: req.edits.length, remembered: req.accepted.length };
    },
    run: async () => ({ action: "moneywiz", argv: [], exit: 0, output: "preview text" }),
    ...over,
  };
  view = render(<FixCategories user="alex" api={api} />);
  return staged;
}

const title = () => screen.getByRole("heading", { level: 3, name: /\$/ }).textContent;
const position = () => screen.getByRole("status", { name: "card position" }).textContent;
const box = () => screen.getByRole("group", { name: "Decide one row" });
const ready = () => screen.findByRole("group", { name: "Decide one row" });
const option = (name: RegExp) => screen.getByRole("button", { name });

describe("Fix categories, one card at a time", () => {
  it("keeps unconfirmed pairs out of the transfer shortcuts in See all rows", async () => {
    const group = "own-move-candidate";
    const rows = cardData.rows.slice(0, 2).map((r, i) => {
      if (!r.story?.card) throw new Error("Missing test card");
      return {
        ...r,
        group,
        cents: i ? 45600 : -45600,
        account: `${CANARY} ${i}`,
        text: i ? "Deposit" : "Purchase",
        merchant: i ? null : "CANARY MARKET",
        story: { ...r.story, card: { ...r.story.card, kind: "possible-transfer" } },
      };
    });
    setup({ decisions: 2, groups: [{ ...cardData.groups[0], word: group, count: 2 }], rows });
    await ready();
    fireEvent.click(option(/See all rows/));
    expect(screen.getByRole("table", { name: "Rows to fix" }).textContent).toContain("CANARY MARKET");
    expect(screen.queryByRole("button", { name: /Yes, one transfer/ })).toBeNull();
  });
  it("never offers a shortcut to link an unconfirmed pair", () => {
    const row = cardData.rows[1];
    const other = { ...cardData.rows[0], gid: "other", linkable: true };
    expect(moveMate({ ...row, suggested: "transfer", matched: other })).toBeNull();
  });
  it("shows the matched merchant before the recommendation, or says it is missing", async () => {
    const rows = cardData.rows.map((r) => ({
      ...r,
      text: "Purchase",
      bank_text: "Purchase",
      merchant: r.pk === 3 ? "CANARY MARKET" : null,
    }));
    setup({ ...cardData, rows });
    await ready();
    expect(screen.getByText("CANARY MARKET")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    expect(screen.getByText(/Merchant unavailable/)).toBeTruthy();
    expect(document.body.textContent).not.toContain("CANARY MARKET");
  });

  it("is the default view, easiest first, with every deciding fact and no click", async () => {
    setup();
    await ready();
    expect(screen.queryByRole("table")).toBeNull();
    // The sure row comes first, though it is the older one.
    expect(position()).toMatch(/1 of 3/);
    expect(title()).toBe(`$12.00 left Alpha ${CANARY}`);
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    const text = document.body.textContent ?? "";
    for (const part of [
      "$456.00 came into Alpha",
      "Sunday, Mar 8, 2026",
      "No category yet",
      "Added by cashcast from a bank file",
      "Transfer between accounts.",
      "Bank's text: moneymovement transfer",
      "MoneyWiz already links that money to Charlie",
      "Possible other side",
      "already a transfer with Charlie",
      "What it is linked to",
      "Likely",
    ])
      expect(text).toContain(part);
    expect(text).not.toMatch(/no matching row/);
    expect(document.querySelector("details.fix-more")).toBeNull();
  });

  it("records one tap, moves on at once, shows Undo, and writes nothing", async () => {
    const staged = setup();
    await ready();
    fireEvent.click(option(/Food > Groceries.*spending/));
    expect(position()).toMatch(/2 of 3/);
    expect(screen.getByRole("status", { name: "last pick" }).textContent).toContain("Food > Groceries");
    expect(screen.getByRole("status", { name: "batch count" }).textContent).toBe("1 decided, 2 left");
    expect(staged).toHaveLength(0);
    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    expect(position()).toMatch(/1 of 3/);
    expect(screen.getByRole("status", { name: "batch count" }).textContent).toBe("0 decided, 3 left");
  });

  it("picks with the number keys and Enter, then sums up the picks before the apply", async () => {
    const staged = setup();
    await ready();
    fireEvent.keyDown(box(), { key: "Enter" });
    expect(position()).toMatch(/2 of 3/);
    fireEvent.keyDown(box(), { key: "1" });
    fireEvent.keyDown(box(), { key: "1" });
    expect(position()).toMatch(/3 of 3 decided/);
    expect(screen.getByRole("heading", { name: "You decided every row here" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() => expect(screen.getByLabelText("preview").textContent).toContain("preview text"));
    // Enter took the sure category; "1" moved the wrong link and then made the new one.
    expect(staged[0].edits.map((e) => e.category || e.other_gid).sort()).toEqual(["Food/Groceries", "o1", "o2"]);
  });

  it("links the other row with one tap when one click can", async () => {
    const staged = setup();
    await ready();
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    fireEvent.click(option(/It is a transfer from Bravo/));
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() => expect(staged.length).toBe(1));
    expect(staged[0].edits[0]).toMatchObject({ transfer_with: `Bravo ${CANARY}`, other_gid: "o2" });
  });

  it("records an outgoing investment without adding another side", async () => {
    const staged: FixStageRequest[] = [];
    setup(cardData, {
      stage: async (_u, req) => {
        staged.push(req);
        return { edits: 1, remembered: 0 };
      },
    });
    await ready();
    fireEvent.click(option(/Transfer options/));
    expect(screen.queryByRole("button", { name: "Gift received for investing" })).toBeNull();
    fireEvent.click(option(/Sent to an untracked investment account/));
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() =>
      expect(staged[0].edits[0]).toMatchObject({
        category: "Untracked investment transfer",
        category_kind: "expense",
        create_category: true,
      }),
    );
    expect(staged[0].edits).toHaveLength(1);
    expect(staged[0].edits[0].transfer_with).toBeUndefined();
  });

  it("offers Another category and Decide later on every card", async () => {
    setup();
    await ready();
    fireEvent.click(option(/Another category/));
    fireEvent.change(screen.getByRole("combobox", { name: "Category" }), { target: { value: "sal" } });
    fireEvent.keyDown(screen.getByRole("combobox", { name: "Category" }), { key: "Enter" });
    expect(screen.getByRole("status", { name: "last pick" }).textContent).toContain("Pay > Salary");
    fireEvent.click(option(/Decide later/));
    expect(position()).toMatch(/3 of 3/);
    expect(screen.getByRole("status", { name: "batch count" }).textContent).toBe("1 decided, 2 left");
  });

  it("accepts all the sure ones only after the preview list", async () => {
    setup();
    await ready();
    fireEvent.click(screen.getByRole("button", { name: "Review 1 sure suggestion" }));
    expect(screen.getByRole("list", { name: "accept rows" }).textContent).toContain("Food > Groceries");
    expect(screen.getByRole("status", { name: "batch count" }).textContent).toBe("0 decided, 3 left");
    fireEvent.click(screen.getByRole("button", { name: "Use the 1 suggestion" }));
    expect(screen.getByRole("status", { name: "batch count" }).textContent).toBe("1 decided, 2 left");
  });

  it("keeps the table under See all rows", async () => {
    setup();
    await ready();
    fireEvent.click(screen.getByRole("button", { name: "See all rows" }));
    expect(screen.getByRole("table", { name: "Rows to fix" }).textContent).toContain("moneymovement transfer");
    fireEvent.click(screen.getByRole("button", { name: "Decide one at a time" }));
    await ready();
  });
});

/** The first card of the fixture, with other answers. */
function oneCard(...choices: FixChoice[]): FixRows {
  const base = cardData.rows[0];
  const story = base.story as NonNullable<typeof base.story>;
  const card = story.card as NonNullable<typeof story.card>;
  const first = { ...card, recommendation: choices[0].label, choices };
  return {
    ...cardData,
    decisions: 1,
    groups: [{ ...cardData.groups[0], count: 1 }],
    rows: [{ ...base, story: { ...story, card: first } }],
  };
}

const later: FixChoice = {
  action: "later",
  label: "Decide later",
  effect: "Nothing changes. It asks again next time.",
};

const secondCopy: FixChoice = {
  action: "delete",
  label: "Delete this second copy",
  effect: "This row is removed from MoneyWiz.",
  other_gid: "o1",
};
const batch = () => screen.getByRole("status", { name: "batch count" }).textContent;
const preview = () => fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));

describe("Fix categories, the edits file holds only what the page shows", () => {
  it("clears a previewed delete on Undo, and the next preview has only the new pick", async () => {
    const staged = setup();
    await ready();
    fireEvent.click(option(/Food > Groceries.*spending/));
    preview();
    await waitFor(() => expect(staged.length).toBe(1));
    expect(staged[0]).toMatchObject({ replace: true });
    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(staged.length).toBe(2));
    expect(staged[1]).toEqual({ edits: [], accepted: [], replace: true });
  });

  it("clears a previewed file when the page is opened again", async () => {
    const first = setup();
    await ready();
    fireEvent.click(option(/Food > Groceries.*spending/));
    preview();
    await waitFor(() => expect(first.length).toBe(1));
    view.unmount();
    const again = setup();
    await waitFor(() => expect(again).toEqual([{ edits: [], accepted: [], replace: true }]));
  });

  it("counts a transfer link on its own line, not as a category change", async () => {
    setup();
    await ready();
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    fireEvent.click(option(/It is a transfer from Bravo/));
    const summary = screen.getByRole("list", { name: "batch summary" }).textContent;
    expect(summary).toContain("1 transfer link joins two rows");
    expect(summary).not.toContain("category");
  });

  it("never offers a delete row under Accept all in the table", async () => {
    const data = oneCard(secondCopy, later);
    setup({ ...data, rows: [{ ...data.rows[0], suggested: "Food/Groceries" }] });
    await ready();
    fireEvent.click(screen.getByRole("button", { name: "See all rows" }));
    expect(screen.queryByRole("button", { name: /Accept all|Review .* sure suggestion/ })).toBeNull();
  });
});

describe("Fix categories, a key held or pressed too soon", () => {
  afterEach(() => vi.restoreAllMocks());

  it("takes one card for one press: a repeat does nothing", async () => {
    setup();
    await ready();
    fireEvent.keyDown(box(), { key: "Enter", repeat: true });
    fireEvent.keyDown(box(), { key: "1", repeat: true });
    expect(batch()).toBe("0 decided, 3 left");
  });

  it("never deletes on Enter in the first 400 ms of a card", async () => {
    let now = 1_000_000;
    vi.spyOn(Date, "now").mockImplementation(() => now);
    setup(oneCard(secondCopy, later));
    await ready();
    fireEvent.keyDown(box(), { key: "Enter" });
    expect(batch()).toBe("0 decided, 1 left");
    // A focused button: the browser's own click is stopped too.
    expect(fireEvent.keyDown(option(/Delete this second copy/), { key: "Enter" })).toBe(false);
    now += 401;
    fireEvent.keyDown(box(), { key: "Enter" });
    expect(batch()).toBe("1 decided, 0 left");
  });
});

describe("Fix categories, a row counted wrongly", () => {
  it("shows a second copy as a delete and stages it as a delete", async () => {
    const staged = setup(oneCard(secondCopy, later));
    await ready();
    expect(screen.queryByRole("button", { name: /Accept all|Review .* sure suggestion/ })).toBeNull();
    fireEvent.click(option(/Delete this second copy/));
    expect(document.body.textContent).toContain("1 row is deleted from MoneyWiz.");
    expect(document.body.textContent).not.toContain("changes category");
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() => expect(staged.length).toBe(1));
    expect(staged[0].edits[0]).toMatchObject({ gid: "g1", delete: true, category: "", copy_of: "o1" });
  });

  it("moves a wrong link with all three rows named", async () => {
    const staged = setup(
      oneCard(
        {
          action: "relink",
          label: "Move the link here",
          effect: "The row in the other account is removed.",
          account: `Bravo ${CANARY}`,
          other_gid: "o1",
          false_gid: "f1",
        },
        later,
      ),
    );
    await ready();
    fireEvent.click(option(/Move the link here/));
    expect(document.body.textContent).toContain("1 wrong transfer link moves");
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    await waitFor(() => expect(staged.length).toBe(1));
    expect(staged[0].edits[0]).toMatchObject({
      gid: "g1",
      relink_from: `Bravo ${CANARY}`,
      other_gid: "o1",
      false_gid: "f1",
    });
  });

  it("decides later with no pick, and offers that once", async () => {
    setup(oneCard(later, { action: "leave", label: "Leave as is", effect: "Nothing changes.", reason: "leave as is" }));
    await ready();
    expect(screen.getAllByRole("button", { name: /Decide later/ })).toHaveLength(1);
    fireEvent.keyDown(box(), { key: "Enter" });
    expect(screen.getByRole("status", { name: "batch count" }).textContent).toBe("0 decided, 1 left");
  });
});

describe("Fix categories, apply is bound to its preview", () => {
  const done = (exit: number, output: string) => ({ action: "moneywiz", argv: [], exit, output });
  /** One pick, previewed, then confirmed. */
  async function applyOne(run: FixCategoriesApi["run"]) {
    const staged: FixStageRequest[] = [];
    setup(cardData, {
      stage: async (_u, req) => {
        staged.push(req);
        return { edits: req.edits.length, remembered: 0, digest: `d${staged.length}` };
      },
      run,
    });
    await ready();
    fireEvent.click(option(/Food > Groceries.*spending/));
    preview();
    fireEvent.click(await screen.findByRole("button", { name: "Back up and apply" }));
    return staged;
  }

  it("ignores every pick, Undo and Preview while Apply runs", async () => {
    let finish = () => {};
    const running = new Promise<void>((done) => {
      finish = done;
    });
    const staged = await applyOne(async (_u, _n, values) => {
      if (!values.dry_run) await running;
      return done(0, "ok");
    });
    const off = (name: string) => screen.getByRole("button", { name, hidden: true }).matches(":disabled");
    expect(screen.queryByRole("button", { name: "Preview changes", hidden: true })).toBeNull();
    expect(off("Undo")).toBe(true);
    fireEvent.keyDown(box(), { key: "1" });
    fireEvent.click(screen.getByRole("button", { name: "Undo", hidden: true }));
    expect(batch()).toBe("1 decided, 2 left");
    expect(staged).toHaveLength(1);
    finish();
  });

  it("sends the digest of the preview to the preview and the apply", async () => {
    const sent: unknown[] = [];
    await applyOne(async (_u, _n, values) => {
      sent.push(values.expect_edits);
      return done(0, "ok");
    });
    await waitFor(() => expect(sent).toEqual(["d1", "d1"]));
  });

  it("removes Apply when a second preview fails", async () => {
    let calls = 0;
    setup(cardData, { run: async () => (++calls === 1 ? done(0, "ok") : done(1, "Failed preview CANARY")) });
    await ready();
    fireEvent.keyDown(box(), { key: "1" });
    fireEvent.click(option(/Preview changes/));
    await screen.findByRole("button", { name: "Back up and apply" });
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    fireEvent.click(option(/Preview changes/));
    await screen.findByText(/Failed preview CANARY/);
    expect(screen.queryByRole("button", { name: "Back up and apply" })).toBeNull();
  });

  it("keeps decisions if Apply leaves out an edit despite exit zero", async () => {
    await applyOne(async (_u, _n, values) =>
      values.dry_run ? done(0, "ok") : done(0, "1 problem; those edits are left out:"),
    );
    await screen.findByText(/those edits are left out/);
    expect(batch()).toBe("1 decided, 2 left");
    expect(screen.queryByRole("button", { name: "Back up and apply" })).toBeNull();
  });

  it("keeps the picks and asks for a new preview when the apply is refused", async () => {
    await applyOne(async (_u, _n, values) =>
      values.dry_run ? done(0, "ok") : done(1, "The edits file is not the one you previewed."),
    );
    await screen.findByText(/is not the one you previewed/);
    expect(batch()).toBe("1 decided, 2 left");
    expect(screen.queryByRole("button", { name: "Back up and apply" })).toBeNull();
  });
});

describe("guided category review", () => {
  function matchingRows(count: number): FixRows {
    const rows = Array.from({ length: count }, (_, i) => ({ ...cardData.rows[2], pk: i + 1, gid: `twin-${i + 1}` }));
    return { rows, decisions: count, groups: [{ ...cardData.groups[0], count }] };
  }

  it("numbers only matching payees, accounts, dates, signed amounts and currencies", () => {
    const [first, second] = matchingRows(2).rows;
    const others = [
      { account: "CANARY different" },
      { merchant: "CANARY different" },
      { day: "2026-03-03" },
      { cents: -first.cents },
      { currency: "USD" },
    ].map((change, i) => ({ ...first, ...change, pk: i + 3, gid: `other-${i}` }));
    const labels = matchingEntries([second, ...others, first]);
    expect([...labels]).toEqual([
      [1, "Matching entry 1 of 2"],
      [2, "Matching entry 2 of 2"],
    ]);
  });

  it("distinguishes five matching entries across cards, saved drafts and table sort order", async () => {
    const data = matchingRows(5);
    setup(data);
    await ready();
    expect(box().textContent).toContain("Matching entry 1 of 5");
    fireEvent.keyDown(box(), { key: "1" });
    expect(screen.getByRole("status", { name: "last pick" }).textContent).toContain("Matching entry 1 of 5");
    expect(box().textContent).toContain("Matching entry 2 of 5");
    view.unmount();
    setup(data);
    await screen.findByText(/Restored 1 pick/);
    expect(box().textContent).toContain("Matching entry 2 of 5");
    fireEvent.click(option(/See all rows/));
    const table = screen.getByRole("table", { name: "Rows to fix" });
    expect(table.textContent?.match(/Matching entry \d of 5/g)).toHaveLength(5);
    expect(table.querySelector(".fix-done")?.textContent).toContain("Matching entry 1 of 5");
    expect(table.textContent).not.toContain("twin-");
  });

  it("reopens only the refused entry and identifies its category while keeping the other draft", async () => {
    const data = matchingRows(2);
    const staged = setup(data, {
      run: async () => ({ action: "moneywiz", argv: [], exit: 1, output: "row #2: CANARY changed" }),
    });
    await ready();
    fireEvent.keyDown(box(), { key: "1" });
    fireEvent.keyDown(box(), { key: "1" });
    preview();
    await waitFor(() => expect(staged.at(-1)?.forget?.[0]).toMatchObject({ gid: "twin-2" }));
    expect(box().textContent).toContain("Matching entry 2 of 2");
    expect(box().textContent).toContain("Food/Groceries");
    expect(box().textContent).toContain("CANARY changed");
    expect(batch()).toBe("1 decided, 1 left");
    view.unmount();
    setup(data);
    await screen.findByText(/Restored 1 pick/);
    expect(box().textContent).toContain("Matching entry 2 of 2");
  });

  it("never drops a later choice when an earlier refusal finishes saving", async () => {
    let finish = () => {};
    const pending = new Promise<void>((resolve) => {
      finish = resolve;
    });
    let forgetting = false;
    setup(matchingRows(2), {
      run: async () => reply("row #1: older preview"),
      stage: async (_user, request) => {
        if (request.forget) {
          forgetting = true;
          await pending;
        }
        return { edits: request.edits.length, remembered: 0 };
      },
    });
    await ready();
    fireEvent.keyDown(box(), { key: "1" });
    preview();
    await waitFor(() => expect(forgetting).toBe(true));
    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    fireEvent.keyDown(box(), { key: "2" });
    finish();
    await waitFor(() => expect(screen.queryByText(/Preparing your preview/)).toBeNull());
    expect(batch()).toBe("1 decided, 1 left");
    expect(box().textContent).toContain("Leave as is");
    expect(screen.queryByText(/older preview/)).toBeNull();
  });

  const mixed: FixRows = {
    ...cardData,
    groups: [
      { ...cardData.groups[0], count: 2 },
      { ...cardData.groups[0], word: "outlier-row", count: 1 },
    ],
    rows: cardData.rows.map((r, i) => (i ? r : { ...r, group: "outlier-row" })),
  };
  const reply = (output: string) => ({ action: "moneywiz", argv: [], exit: 0, output });

  it("starts with every group, restores picks after reload and respects a group link", async () => {
    setup(mixed);
    await ready();
    expect(position()).toMatch(/1 of 3/);
    fireEvent.keyDown(box(), { key: "Enter" });
    view.unmount();
    setup(mixed);
    await screen.findByText(/Restored 1 pick/);
    expect(batch()).toBe("1 decided, 2 left");
    expect(position()).toMatch(/2 of 3/);
    view.unmount();
    window.history.replaceState(null, "", "#/fixcategories?group=outlier-row");
    try {
      setup(mixed);
      await ready();
      expect(position()).toMatch(/1 of 1/);
    } finally {
      window.history.replaceState(null, "", "/");
    }
  });

  it("shows a slow preview, discards stale results and keeps the newer answer", async () => {
    let finish = () => {};
    const held = new Promise<void>((resolve) => {
      finish = resolve;
    });
    setup(cardData, {
      run: async () => {
        await held;
        return reply("Old preview");
      },
    });
    await ready();
    fireEvent.keyDown(box(), { key: "Enter" });
    preview();
    expect(await screen.findByText(/Preparing your preview/)).toBeTruthy();
    fireEvent.keyDown(box(), { key: "1" });
    finish();
    await screen.findByText(/Your choices changed/);
    expect(batch()).toBe("2 decided, 1 left");
    expect(screen.queryByText("Old preview")).toBeNull();
    expect(screen.queryByRole("button", { name: "Back up and apply" })).toBeNull();
  });

  it.each(["Verified 0 of 1 changes.", "No verification available"])(
    "does not settle a row without complete verification: %s",
    async (output) => {
      const staged = setup(cardData, { run: async (_u, _n, v) => reply(v.dry_run ? "Preview" : output) });
      await ready();
      fireEvent.keyDown(box(), { key: "Enter" });
      preview();
      fireEvent.click(await screen.findByRole("button", { name: "Back up and apply" }));
      await screen.findByText(/Could not verify every change/);
      expect(batch()).toBe("1 decided, 2 left");
      expect(staged.flatMap((s) => s.accepted)).toEqual([]);
    },
  );

  it("retries saving the confirmed category without applying the edits twice", async () => {
    let writes = 0;
    let saves = 0;
    setup(cardData, {
      run: async (_u, _n, v) => {
        if (v.dry_run) return reply("Preview");
        writes++;
        return reply("Verified 1 of 1 changes.");
      },
      stage: async (_u, req) => {
        if (req.accepted.length && ++saves === 1) throw Error("CANARY save failed");
        return { edits: req.edits.length, remembered: req.accepted.length };
      },
    });
    await ready();
    fireEvent.keyDown(box(), { key: "Enter" });
    preview();
    fireEvent.click(await screen.findByRole("button", { name: "Back up and apply" }));
    await screen.findByText(/CANARY save failed/);
    expect(batch()).toBe("1 decided, 2 left");
    expect(screen.queryByRole("button", { name: "Back up and apply" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Retry saving decisions" }));
    await screen.findByText(/Changes verified and saved/);
    expect(saves).toBe(2);
    expect(writes).toBe(1);
  });

  it("remembers only confirmed categories after verification, never during preview", async () => {
    let rows = cardData;
    const staged = setup(cardData, {
      load: async () => rows,
      run: async (_u, _n, v) => {
        if (v.dry_run) return reply("Preview");
        rows = { ...cardData, rows: cardData.rows.filter((r) => r.pk !== 3) };
        return reply("Verified 1 of 1 changes.");
      },
    });
    await ready();
    fireEvent.keyDown(box(), { key: "Enter" });
    preview();
    const confirm = await screen.findByRole("button", { name: "Back up and apply" });
    expect(staged.flatMap((s) => s.accepted)).toEqual([]);
    expect(screen.getByText(/Preview ready/)).toBeTruthy();
    fireEvent.click(confirm);
    await screen.findByText(/Changes verified and saved/);
    expect(staged.flatMap((s) => s.accepted)).toEqual([{ gid: "g3", reason: "Category confirmed in MoneyWiz" }]);
    await waitFor(() => expect(position()).toMatch(/1 of 2/));
  });

  it("keeps the current card when transfer checks arrive after the review starts", async () => {
    let release = () => {};
    const waiting = new Promise<void>((resolve) => {
      release = resolve;
    });
    setup(cardData, {
      transfers: async () => {
        await waiting;
        return { pairs: [] };
      },
    });
    await ready();
    fireEvent.click(option(/^Skip$/));
    expect(position()).toMatch(/2 of 3/);
    release();
    await waitFor(() => expect(position()).toMatch(/No category/));
    expect(position()).toMatch(/2 of 3/);
  });
});
