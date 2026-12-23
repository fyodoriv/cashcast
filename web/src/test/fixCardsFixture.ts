// Synthetic rows for the decision cards. Invented names and amounts, canary strings.
import type { FixCard, FixChoice, FixRow, FixRows, FixStory } from "../types";

export const CANARY = "CANARY";

const leave: FixChoice = {
  action: "leave",
  label: "Leave as is",
  effect: "Nothing changes in MoneyWiz. Your income for March 2026 stays the same. cashcast stops asking.",
  reason: "leave as is",
};
const category = (path: string, effect: string): FixChoice => ({
  action: "category",
  label: path.replace("/", " > "),
  effect,
  category: path,
});

const story = (card: FixCard, over: Partial<FixStory> = {}): FixStory => ({
  what: "",
  others: [],
  no_other: null,
  before: [],
  before_counts: [],
  effects: [],
  usual: null,
  card,
  ...over,
});

const card = (over: Partial<FixCard> & Pick<FixCard, "title" | "choices">): FixCard => ({
  kind: "unknown",
  text_words: null,
  added_by: "Added by cashcast from a bank file",
  sentence: "Nothing settles it.",
  recommendation: over.choices[0].label,
  confidence: "not-sure",
  reason: "A reason.",
  trail: [],
  ...over,
});

const row = (pk: number, over: Partial<FixRow>): FixRow => ({
  pk,
  gid: `g${pk}`,
  entity: "DepositTransaction",
  day: "2026-03-08",
  account: `Alpha ${CANARY}`,
  text: `Shop ${CANARY}`,
  memo: "Added by cashcast",
  cents: 45600,
  currency: "CAD",
  category: "",
  category_kind: null,
  suggested: null,
  why: null,
  group: "uncategorized",
  ...over,
});

const other = (gid: string, linked: string | null) => ({
  day: "2026-03-08",
  account: `Bravo ${CANARY}`,
  text: `Out ${CANARY}`,
  cents: -45600,
  currency: "CAD",
  linked,
  gid,
  linkable: !linked,
});

const trail = (linked: boolean): FixCard["trail"] => [
  {
    role: "this",
    day: "2026-03-08",
    account: `Alpha ${CANARY}`,
    text: "x",
    cents: 45600,
    currency: "CAD",
    linked: null,
  },
  {
    role: "other",
    day: "2026-03-08",
    account: `Bravo ${CANARY}`,
    text: "y",
    cents: -45600,
    currency: "CAD",
    linked: linked ? `Charlie ${CANARY}` : null,
  },
  ...(linked
    ? [
        {
          role: "partner" as const,
          day: "2026-03-08",
          account: `Charlie ${CANARY}`,
          text: "z",
          cents: 45600,
          currency: "CAD",
          linked: `Bravo ${CANARY}`,
        },
      ]
    : []),
];

const rows: FixRow[] = [
  row(1, {
    text: "moneymovement transfer",
    story: story(
      card({
        kind: "linked-elsewhere",
        title: `$456.00 came into Alpha ${CANARY}`,
        text_words: "Transfer between accounts",
        sentence: `$456.00 left Bravo ${CANARY} the same day. MoneyWiz already links that money to Charlie ${CANARY}, so this can be the same money counted twice, or the link goes to the wrong account.`,
        confidence: "likely",
        reason: "A bank file shows the money in this account, not in the linked one.",
        choices: [leave],
        trail: trail(true),
      }),
      { others: [other("o1", `Charlie ${CANARY}`)] },
    ),
  }),
  row(2, {
    day: "2026-03-07",
    story: story(
      card({
        kind: "one-other-side",
        title: `$456.00 came into Alpha ${CANARY} again`,
        confidence: "likely",
        choices: [
          {
            action: "link",
            label: `It is a transfer from Bravo ${CANARY}`,
            effect: "Your income for March 2026 goes down by $456.00. The two rows become one transfer.",
            account: `Bravo ${CANARY}`,
            other_gid: "o2",
          },
          leave,
        ],
        trail: trail(false),
      }),
      { others: [other("o2", null)] },
    ),
  }),
  row(3, {
    day: "2026-03-02",
    cents: -1200,
    story: story(
      card({
        kind: "rule",
        sentence: "This is probably Food > Groceries.",
        reason: "3 of 3 earlier rows from this payee are in it.",
        trail: [
          {
            role: "this",
            day: "2026-03-02",
            account: `Alpha ${CANARY}`,
            text: "x",
            cents: -1200,
            currency: "CAD",
            linked: null,
          },
        ],
        title: `$12.00 left Alpha ${CANARY}`,
        confidence: "sure",
        choices: [
          category("Food/Groceries", "It moves to this category. Your spending for March 2026 stays the same."),
          leave,
        ],
      }),
      {
        before: [{ day: "2026-02-02", cents: -1100, currency: "CAD", category: "Food/Groceries" }],
        before_counts: [{ category: "Food/Groceries", count: 3 }],
      },
    ),
  }),
];

export const cardData: FixRows = {
  decisions: 3,
  groups: [{ word: "uncategorized", title: "Rows with no category", count: 3, status: "needs-decision", note: "n" }],
  rows,
};
