// E*TRADE stock plan (Morgan Stanley at Work): Benefit History and one Gains &
// Losses spreadsheet per tax year (.xlsx) every run, the plan's current account
// value, and (monthly) the statements ZIP, opened here into its PDFs. Brokerage
// rows and balances come from the API (`bin/cashcast api download etrade`), not
// from this script.
//
// Seen live in the owner's Chrome (masked outline): signed-in pages show a "Log
// Off" link; the stock plan lives at /etx/sp/stockplan with an Overview page, a
// "My Account" link that opens tabs (Benefit History, Gains & Losses), and a
// "Download" menu with "Download Expanded". Dates and gaps: the playbook.

import type { Locator, Page, Request } from "playwright-core";
import { parseCents, promo, say, Stop, type Session, type Site } from "../site.ts";
import { MONEY_PAGES } from "../money-guard.ts";

const STOCK_PLAN = "https://us.etrade.com/etx/sp/stockplan";
const DOCUMENTS = "https://us.etrade.com/etx/pxy/accountdocs";

/** Our own list: trade, sell, exercise, buy and order pages move money (or place
 * an order). None of these was seen on the site; the paths below were. */
const ETRADE_MONEY = /\/(?:trade|trading|sell|buy|exercise|orders?|equity-?orders?|stock-?orders?|place-?order|transfer-?shares|wires?)(?:\.[a-z]+)?(?=[\/?#]|$)/i;
export const ETRADE_MONEY_PAGES = new RegExp(`${MONEY_PAGES.source}|${ETRADE_MONEY.source}`, "i");

/** A tab of the stock plan's "My Account" area. The tabs only show after the
 * "My Account" link was clicked once. */
async function openTab(s: Session, p: Page, name: RegExp) {
  const tab = p.getByRole("tab", { name });
  if (!(await tab.first().isVisible())) await s.click(p.getByRole("link", { name: /^my account$/i }));
  await s.click(tab);
}

/** "Download" opens a menu; "Download Expanded" starts the file. */
function downloadExpanded(s: Session, p: Page) {
  return async () => {
    const item = p.getByRole("menuitem", { name: /^download expanded$/i });
    // A second try can find the menu still open: "Download" would close it.
    if (!(await item.first().isVisible())) await s.click(p.getByRole("button", { name: /^download$/i }));
    await s.click(item);
  };
}

const BEFORE = "data-cashcast-before";

/** Marks the messages on the page now. The mark goes when its element is hidden
 * or removed, so a marked one that shows has been there since before. */
async function markBefore(messages: Locator) {
  await messages.locator("visible=true").evaluateAll((els, mark) => {
    for (const el of els) {
      el.setAttribute(mark, "");
      const watch = new MutationObserver(() => {
        if (el.isConnected && el.checkVisibility()) return;
        el.removeAttribute(mark);
        watch.disconnect();
      });
      watch.observe(document, { subtree: true, childList: true, attributes: true });
    }
  }, BEFORE);
}

/** Clicks "Apply" and waits for the requests it starts: until they end, the
 * page can still show the year before. */
async function applyAndSettle(s: Session, p: Page) {
  const open = new Set<Request>();
  const began = (r: Request) => void (/^(xhr|fetch)$/.test(r.resourceType()) && open.add(r));
  const ended = (r: Request) => void open.delete(r);
  p.on("request", began).on("requestfinished", ended).on("requestfailed", ended);
  try {
    await s.click(p.getByRole("button", { name: /^apply$/i }));
    const until = Date.now() + s.opts.stepMs;
    do await p.waitForTimeout(100);
    while (open.size > 0 && Date.now() < until);
  } finally {
    p.off("request", began).off("requestfinished", ended).off("requestfailed", ended);
  }
}

const taxYearBox = (p: Page) =>
  p.locator("label").filter({ hasText: /^tax year$/i }).locator("xpath=following::button[@role='combobox'][1]");

/** The words of a page that failed: never an empty year. */
const BROKEN = /wrong|error|unable|unavailable|sorry|later|did\s?n.?t|load|temporar|problem|issue/i;
const FAILURE = new RegExp(`${BROKEN.source}|again|retry|could\\s?n.?t|can.?t|cannot`, "i");
/** The page's own words for an empty year (read as single words in the live run of
 * 2026-12-23); its hint says "try again", which alone would look like a failure. Every other failure word still counts. */
const NOTHING_SOLD = /\bnot\b[^.]*\bfind any (?:gains|losses)\b/i;
const KNOWN_WORDS = ["wrong", "error", "again", "retry", "unable", "unavailable", "sorry", "later", "no", "not", "any", "find", "found", "data", "results", "gains", "losses", "sales", "sold", "year", "filter", "filters", "select", "adjust", "change", "try", "load"];

export const etrade: Site = {
  id: "etrade",
  start: "https://us.etrade.com/home",
  // The start page redirects through a page the money guard blocks; the stock
  // plan address does not.
  home: STOCK_PLAN,
  signedIn: (p) => p.getByRole("link", { name: /^log off$/i }),
  signedInAddress: { host: "us.etrade.com", path: "/etx/hw/" },
  signIn: {
    username: (p) => p.getByLabel(/^user id$/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^log on$/i }),
  },
  popups: [promo(/survey|offer|new/i)],
  moneyPages: ETRADE_MONEY_PAGES,
  async run(s) {
    const p = s.page;
    await s.step("open stock plan", async () => {
      // A stock-plan-only sign-in may land here already; otherwise the account
      // overview has a "Stock Plan" link.
      if (!p.url().startsWith(STOCK_PLAN)) await s.click(p.getByRole("link", { name: /stock plan/i }));
      await s.see(p.getByRole("link", { name: /^overview$/i }));
    });
    // The stock plan's value counts vested shares only (the Overview tile "Current
    // account value"); the "Total" tile adds unvested grants. The cash column of
    // the Holdings table was not seen as dollars: cash comes from the statements.
    await s.soft("read balances", async () => {
      const tip = p.getByRole("button", { name: /current account value$/i }).locator("visible=true");
      await s.see(tip);
      const tile = tip.first().locator("xpath=ancestor::div[contains(., '$')][1]");
      const amount = /-?\$\s?[\d,]+\.\d{2}/.exec(await tile.innerText())?.[0];
      if (!amount) throw new Stop("drift", s.current);
      s.balance("ETRADE", "investment", parseCents(amount));
    });
    await s.soft("benefit history", async () => {
      await openTab(s, p, /^benefit history$/i);
      // Once the menu opened and no file started (seen 2026-12-23): ask once more.
      const get = () => s.download("benefit-history", "xlsx", downloadExpanded(s, p));
      await get().catch(async (e) => {
        if (!(e instanceof Error && e.name === "TimeoutError")) throw e;
        await get();
      });
    });
    // One file per tax year the page lists. The chosen option shows a check mark
    // in its text, so options are picked by position, and the year is read from the
    // box after the pick.
    const options = () => p.getByRole("option").filter({ hasNotText: /custom/i });
    const count = await s.step("list tax years", async () => {
      await openTab(s, p, /^gains (&|and) losses$/i);
      await s.click(taxYearBox(p));
      await s.see(options());
      const n = await options().count();
      await s.click(options().first());
      return n;
    });
    // A year whose Download button is shown but turned off says the year holds nothing.
    // A year with no Download button at all, and no empty message, may mean a renamed
    // button: a named gap. When no year gave a file and none said it was empty, the
    // run fails: a year with sales gives a file, and a button that never turns on, or
    // never shows, is a page change.
    let given = 0, said = 0, off = 0, silent = 0;
    for (let i = 0; i < count; i++) {
      await s.soft(`gains and losses ${i + 1}`, async () => {
        await s.click(taxYearBox(p));
        await s.click(options().nth(i));
        const year = /\d{4}/.exec(await taxYearBox(p).innerText())?.[0];
        if (!year) throw new Stop("drift", s.current);
        const empty = p.getByText(/\bno (data|results|records|transactions|gains|sales|activity)\b/i);
        // The page's empty state (outlined 2026-12-23): an icon, a line and a hint after
        // "Apply", and no table. Told by its shape: its wording is not known to us.
        // The same shape with the words of a failure is not an empty year.
        const after = p.getByRole("button", { name: /^apply$/i }).first();
        const notice = after.locator("xpath=following::div[i and not(*[2])]/following-sibling::div[p and div]").locator("visible=true")
          .filter({ hasNotText: FAILURE }).or(after.locator("xpath=following::div[p and div]").locator("visible=true").filter({ hasText: NOTHING_SOLD, hasNotText: BROKEN }));
        const messages = empty.or(notice);
        await markBefore(messages);
        await applyAndSettle(s, p);
        // A message from before "Apply" is the year before's until it goes, or
        // names the picked year. One that just stays tells nothing.
        const old = messages.and(p.locator(`[${BEFORE}]`)).filter({ hasNotText: year, visible: true }).first();
        if (!(await old.waitFor({ state: "hidden", timeout: s.opts.stepMs }).then(() => true, () => false))) {
          say("etrade", `tax year ${i + 1}: could not tell whether ${year} is empty`, false);
          s.notes.push(`gains and losses ${i + 1}: could not tell whether ${year} is empty`);
          s.gaps.push(`gains and losses ${i + 1}`);
          return;
        }
        // A year without sales shows the page's own empty message: not a gap.
        // A year the page lists but holds nothing for can have no usable Download button.
        const button = p.getByRole("button", { name: /^download$/i }).first();
        const table = after.locator("xpath=following::*[self::table or @role='table' or @role='grid']").locator("visible=true");
        // The year's outcome: its empty message or notice, or the Download button.
        await empty.or(button).or(notice).locator("visible=true").first()
          .waitFor({ state: "visible", timeout: s.opts.stepMs }).catch(() => {});
        if (await empty.first().isVisible()) {
          said++;
          say("etrade", `tax year ${i + 1}: nothing to download`, false);
          return;
        }
        const shown = await button.isVisible();
        if (!shown && (await notice.count()) > 0 && (await table.count()) === 0) {
          said++;
          say("etrade", `tax year ${i + 1}: nothing to download (the page shows an empty notice)`, false);
          return;
        }
        if (!shown) {
          silent++;
          // Our own words only, so the next fix knows what kind of notice it was.
          const text = await notice.first().or(after.locator("xpath=following::div[p and div]").first()).first().innerText({ timeout: 1000 }).catch(() => "");
          s.notes.push(`gains and losses ${i + 1}: words of the notice we know: ${KNOWN_WORDS.filter((w) => new RegExp(`\\b${w}\\b`, "i").test(text)).join(", ") || "none"}`);
          say("etrade", `tax year ${i + 1}: no Download button and no empty message`, false);
          s.gaps.push(`gains and losses ${i + 1}`);
          await s.outline(`gains and losses ${i + 1}`).catch(() => {});
          return;
        }
        // The button can turn on a moment after it shows.
        const until = Date.now() + Math.min(s.opts.stepMs / 2, 8000);
        while (!(await button.isEnabled()) && Date.now() < until) await p.waitForTimeout(200);
        if (!(await button.isEnabled())) {
          off++;
          say("etrade", `tax year ${i + 1}: nothing to download (its button is off)`, false);
          return;
        }
        await s.download(`gains-losses-${year}`, "xlsx", downloadExpanded(s, p));
        given++;
      });
    }
    if (given === 0 && said === 0 && silent + off > 0) throw new Stop("drift", "gains and losses");
    if (!s.opts.monthly) return;
    // The Documents page, its timeframe list and its Download menu were seen; a
    // row checkbox click and the ZIP itself were not, so a change there shows as
    // the gap "statements".
    await s.soft("statements", async () => {
      await p.goto(DOCUMENTS, { timeout: s.opts.stepMs });
      await s.click(p.getByRole("button", { name: /^timeframe/i }));
      await s.click(p.getByRole("option", { name: /^last 12 months$/i }));
      await s.click(p.getByRole("button", { name: /^apply$/i }));
      // No select-all: each row has its own checkbox (first page of rows only).
      const boxes = p.getByRole("checkbox", { name: /select/i });
      await s.see(boxes);
      for (const box of await boxes.all()) await box.check({ force: true });
      await s.download("statements", "zip", async () => {
        await s.click(p.getByRole("button", { name: /^download$/i }));
        await s.click(p.getByRole("menuitem", { name: /^download selections as one file$/i }));
      });
    });
  },
};
