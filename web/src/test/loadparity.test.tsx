/// <reference types="vite/client" />
import { describe, expect, it } from "vitest";
import { VIEWS } from "../App";

const sources = import.meta.glob(["../App.tsx", "../views/*.tsx", "../useReviewRead.ts"], {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;
const src = (name: string) => sources[`../views/${name}.tsx`] ?? sources[`../${name}.tsx`] ?? "";

/** The view file for each view id in the app's menu. */
const FILE: Record<string, string> = {
  actions: "Actions",
  banksync: "BankSync",
  categories: "Categories",
  citizenship: "CitizenshipTest",
  documents: "Documents",
  fixcategories: "FixCategories",
  groceries: "Groceries",
  relocation: "Relocation",
  forecast: "Strategy",
  weekly: "Weekly",
};
/** Views that draw from the plan: App reads the plan once, with the shared status. */
const FROM_PLAN = [
  "overview",
  "net",
  "review",
  "cashback",
  "credit",
  "reserve",
  "tax",
  "payments",
  "budget",
  "alternatives",
  "holdings",
  "services",
  "knowledge",
  "privacy",
];
/** Views with no engine call at all. */
const LOCAL = ["citizenship"];

it("keeps the Holdings route in Records", () => {
  expect(VIEWS.filter((v) => v.id === "holdings").map((v) => v.group)).toEqual(["Records"]);
});

const calls = (text: string) => /from "\.\.\/api"|api\.(load|list|read|run)\(/.test(text);
const shared = (text: string) => /from "\.\.?\/LoadStatus"/.test(text) && /useRead|useTask/.test(text);

describe("every view handles every loading state through the shared status", () => {
  it("lists every view in the menu: from the plan, local, or a view file", () => {
    const known = new Set([...FROM_PLAN, ...LOCAL, ...Object.keys(FILE)]);
    expect(VIEWS.map((v) => v.id).filter((id) => !known.has(id))).toEqual([]);
    expect(Object.keys(sources).length).toBeGreaterThan(10);
  });

  it("reads the plan and the people with the shared status", () => {
    const app = src("App");
    expect(app).toMatch(/useRead\(`plan\|/);
    expect(app).toMatch(/useRead\("users"/);
    expect(app).not.toMatch(/Loading your plan/);
  });

  for (const [id, file] of Object.entries(FILE)) {
    const view = src(file);
    const text = view.includes("useReviewRead(") ? `${view}\n${sources["../useReviewRead.ts"]}` : view;
    if (LOCAL.includes(id)) {
      it(`${file} makes no engine call`, () => expect(calls(text)).toBe(false));
      continue;
    }
    it(`${file} reads and acts through the shared status`, () => {
      expect(shared(text)).toBe(true);
      // No bare "Loading…" and no private copy of a spinner.
      expect(text).not.toMatch(/>\s*Loading…?\s*<|Loading relocation|Retry loading/);
      if (/api\.run\(/.test(text)) {
        // Every action shows its own busy state and blocks a second click while it runs.
        expect(text).toMatch(/useTask|aria-busy/);
        expect(text).toMatch(/disabled=\{/);
      }
    });
  }

  it("makes no view a private copy of the shared part", () => {
    for (const [path, text] of Object.entries(sources)) {
      if (path.endsWith("/App.tsx")) continue;
      const copy = /load-skeleton|new AbortController/.test(text);
      expect(copy ? `${path} has a private copy` : path).toBe(path);
    }
  });
});
