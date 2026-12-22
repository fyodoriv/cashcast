// TD EasyWeb: balances from Accounts Overview, one QFX for every account
// from its Download icon, and (monthly) e-statements through the page's own
// statement list. connectors/playbooks/td.md describes the same steps by hand.

import { DECLINE, lastFour, parseCents, promo, say, Stop, type Session, type Site } from "../site.ts";
import { MONEY_PAGES } from "../money-guard.ts";
import { readAccounts } from "./common.ts";

interface Doc {
  documentId: string;
  date: string;
}

const summary = 'tduf-balance-summary[role="table"]';
const accountRow = 'tduf-balance-summary-account-row-content [role="row"]';
const offer = /offer|special|pre-approved|did you know|limited time/i;
const radar = 'ezw-radar-container [role="dialog"]';

// My Accounts groups rows under a total. Only individual rows have account IDs.
async function readSummary(s: Session, title: RegExp, kind: "bank" | "card") {
  const p = s.page;
  const group = p.locator(summary).filter({ has: p.getByText(title) });
  const rows = group.locator(accountRow);
  await s.see(rows);
  for (const row of await rows.all()) {
    const cells = await row.getByRole("cell").allInnerTexts();
    try {
      const cents = parseCents(cells[1]);
      s.balance(lastFour(cells[0]), kind, kind === "card" ? -cents : cents);
    } catch {
      throw new Stop("drift", "read balances");
    }
  }
}

export const td: Site = {
  id: "td",
  start: "https://easyweb.td.com/",
  home: "https://easyweb.td.com/ui/ew/fs",
  // Seen 2026-12-21: My Accounts is easyweb.td.com/ui/ew/...; its sign-in is authentication.td.com.
  signedInAddress: { host: "easyweb.td.com", path: "/ui/ew/" },
  signedIn: (p) => p.getByRole("heading", { name: /^accounts overview$/i })
    .or(p.locator(`${summary} ${accountRow}`)),
  signIn: {
    username: (p) => p.getByLabel(/username or access card/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^login$/i }),
  },
  // A promotion shows after sign-in (seen 2026-12-06).
  popups: [promo(offer), {
    find: (p) => p.getByRole("alertdialog", { name: offer }),
    close: (p) => p.getByRole("alertdialog", { name: offer }).getByRole("button", { name: DECLINE }),
  }, {
    find: (p) => p.locator(radar),
    close: (p) => p.locator(radar).getByText(/^close$/i),
  }],
  dialogs: [/download/i],
  // The card page asks for this transfer form by itself (seen 2026-12-21).
  moneyPages: new RegExp(`OCATransferInServlet|${MONEY_PAGES.source}`, "i"),
  async run(s) {
    const p = s.page;
    await s.step("read balances", async () => {
      // The address alone can count as signed in before the rows are drawn.
      await s.see(p.locator(`${summary} ${accountRow}`).or(p.getByRole("table", { name: /banking/i })));
      if (await p.locator(`${summary} ${accountRow}`).first().isVisible()) {
        await readSummary(s, /^banking\s*$/i, "bank");
        await readSummary(s, /^credit cards\s*$/i, "card");
        return;
      }
      await readAccounts(s, p.getByRole("table", { name: /banking/i }), "bank", /^account$/i, /^balance$/i);
      await readAccounts(s, p.getByRole("table", { name: /credit cards/i }), "card", /^account$/i, /^balance$/i);
    });
    await s.step("download all accounts", async () => {
      const download = p.getByRole("button", { name: /^download$/i });
      if (!(await download.first().isVisible())) {
        // The compact summary can hide the all-accounts download.
        await p.setViewportSize({ width: 1600, height: 1000 });
      }
      await s.click(download);
      const dialog = p.getByRole("dialog", { name: /download/i }).or(
        p.getByRole("dialog").filter({ has: p.getByRole("heading", { name: /^download account activity$/i }) }),
      );
      await s.see(dialog);
      const format = dialog.getByRole("combobox", { name: /^download format$/i });
      if (await format.isVisible()) {
        // Leave room for the footer banner without changing cookie preferences.
        await p.setViewportSize({ width: 1600, height: 1300 });
        await s.click(format);
        await s.click(p.getByRole("option", { name: /\bquicken$/i }));
        const groups = dialog.getByRole("checkbox", { name: /^(?:de)?select all\s*$/i });
        await s.see(groups);
        // Each group changes its label to Deselect all after selection.
        const count = await groups.count();
        for (let i = 0; i < count; i++) await groups.nth(i).check();
      } else {
        await dialog.getByLabel(/quicken/i).check();
      }
      await s.download("all-accounts", "qfx", () => s.click(dialog.getByRole("button", { name: /^download$/i })));
    });
    // The all-accounts download holds only the most recent statement period, so
    // rows since the last statement come from each account's Account Activity page
    // (30 days or more; overlapping rows are dropped on import). Seen 2026-12-21.
    // The account's name is the first link of a row's first cell. No other link is clicked.
    const named = '[role="cell"]:first-child a';
    const links = p.locator(`${summary} ${accountRow}`).filter({ has: p.locator(named) });
    const link = (i: number) => links.nth(i).locator(named).first();
    const accountCount = await links.count();
    const home = p.url();
    const rows = p.locator(`${summary} ${accountRow}`).first();
    // Back to My Accounts: the link that shows (the page has hidden copies), else its address.
    const overview = async () => {
      const back = p.getByRole("link", { name: /^my accounts$/i }).locator("visible=true").first();
      const clicked = await back.waitFor({ timeout: 5000 }).then(() => s.click(back, 5000)).then(() => true, (e) => {
        if (e instanceof Stop && e.reason === "blocked") throw e;
        return false;
      });
      if (!clicked) await p.goto(home, { timeout: s.opts.stepMs });
      await s.see(rows);
    };
    for (let i = 0; i < accountCount; i++) {
      // A page that stalls (the card's legacy page, seen 2026-12-21) skips that account only:
      // the files already staged and the other accounts still count. Popups and blocks still stop the run.
      try {
      await s.step(`download activity ${i + 1}`, async () => {
        let asked = false;
        let saved = false;
        const get = async () => {
        const blocked = s.moneyBlocked;
        await s.click(link(i));
        // The account page replaces the rows. A link that goes straight to a money
        // page leaves them, and My Accounts has its own Download button: a gap at once.
        const end = Date.now() + s.opts.stepMs;
        while (await rows.isVisible()) {
          if (s.moneyBlocked > blocked || Date.now() > end) throw new Stop("drift", s.current);
          await p.waitForTimeout(100);
        }
        // A card goes through a hand-over to TD's older site (seen 2026-12-21):
        // nothing on the way is the card page.
        if (new URL(p.url()).pathname.startsWith("/waw/ezw/")) {
          await p.waitForURL(/\/waw\/webui\/acct\//, { timeout: s.opts.stepMs });
        }
        // The card page's only Download loads the guarded transfer address (seen
        // 2026-12-21). Never click it: the newest card rows are a named gap.
        if (new URL(p.url()).pathname.startsWith("/waw/webui/acct/")) {
          s.gaps.push(`download activity ${i + 1}`);
          say("td", "card rows since the last statement: not fetched (TD opens a blocked address)", false);
          await overview();
          return;
        }
        const none = p.getByText(/no transactions found/i).locator("visible=true").first();
        // A bank account shows a date-range filter; a card shows its statement period.
        const download = p.getByRole("button", { name: /^download$/i }).first();
        await s.see(download.or(none));
        // The Download button shows before the rows load: give an empty account time to say so.
        await none.waitFor({ state: "visible", timeout: 5000 }).catch(() => {});
        if (await none.isVisible()) {
          // An account with no activity has no Download button: nothing to save.
          await overview();
          return;
        }
        await s.click(download);
        // The card page has other dialogs, among them one that pays the balance:
        // only the one with the period or format choice is ours.
        const dialog = p.getByRole("dialog")
          .filter({ has: p.getByRole("combobox", { name: /select period|download format/i }) }).first();
        await s.see(dialog);
        // A card downloads one statement period at a time: the rows since the last statement.
        const period = dialog.getByRole("combobox", { name: /select period/i });
        if (await period.count()) {
          await s.click(period);
          await s.click(p.getByRole("option", { name: /since last statement/i }));
        }
        const format = dialog.getByRole("combobox", { name: /download format/i });
        // TD remembers the last format: the list option and the shown value would both match.
        if (!/\bquicken\b/i.test(await format.innerText())) {
          await s.click(format);
          await s.click(p.getByRole("option", { name: /\bquicken$/i }));
        }
        asked = true;
        await s.download(`activity-${i + 1}`, "qfx", () => s.click(dialog.getByRole("button", { name: /^download$/i })));
        // The panel stays open after a download and covers My Accounts.
        saved = true;
        await s.click(dialog.getByRole("button", { name: /^close$/i }));
        await overview();
        };
        // TD sometimes starts no file: open the account again and ask once more.
        await get().catch(async (e) => {
          if (!(asked && e instanceof Error && e.name === "TimeoutError")) throw e;
          await overview();
          // A file saved before the stall is kept: asking again would save it twice.
          if (!saved) await get();
        });
      });
      } catch (e) {
        if (!(e instanceof Stop) || e.reason !== "drift") throw e;
        s.gaps.push(`download activity ${i + 1}`);
        say("td", `skipped download activity ${i + 1} (${e.reason}); the other accounts continue`, false);
        // Back to the overview once; if that fails too, stop trying more accounts.
        const back = p.locator(`${summary} ${accountRow}`).first();
        if (!(await back.isVisible().catch(() => false))) {
          await p.goto(home, { timeout: s.opts.stepMs }).catch(() => {});
          if (!(await back.waitFor({ state: "visible", timeout: s.opts.stepMs }).then(() => true, () => false))) break;
        }
      }
    }
    if (!s.opts.monthly) return;
    const keys = await s.step("list statement accounts", async () => {
      const hrefs = await p.getByRole("link", { name: /statements/i }).evaluateAll((as) =>
        as.map((a) => (a as HTMLAnchorElement).href),
      );
      const out = hrefs.map((h) => new URL(h).searchParams.get("accountKey")).filter((k): k is string => !!k);
      if (out.length === 0) throw Object.assign(new Error("no statement links"), { name: "TimeoutError" });
      return out;
    });
    const year = s.opts.today.slice(0, 4);
    for (const [i, key] of keys.entries()) {
      await s.step(`statements for account ${i + 1}`, async () => {
        const list = await s.json<{ documents?: Doc[] }>(
          `https://easyweb.td.com/waw/api/edelivery/estmt/documentlist?accountKey=${encodeURIComponent(key)}&period=${year}&documentType=ESTMT`,
        );
        const newest = (list.documents ?? []).sort((a, b) => b.date.localeCompare(a.date))[0];
        if (!newest) return;
        const detail = await s.json<{ content?: string }>(
          `https://easyweb.td.com/waw/api/edelivery/estmt/documentdetail?documentKey=${encodeURIComponent(newest.documentId)}`,
        );
        if (!detail.content) throw Object.assign(new Error("no statement"), { name: "TimeoutError" });
        await s.save(`statement-${i + 1}-${newest.date}`, "pdf", Buffer.from(detail.content, "base64"));
      });
    }
  },
};
