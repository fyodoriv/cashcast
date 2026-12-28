// TD EasyWeb: balances from Accounts Overview, one QFX for every account
// from its Download icon, and (monthly) e-statements through the page's own
// statement list. connectors/playbooks/td.md describes the same steps by hand.

import { DECLINE, lastFour, looksLike, parseCents, promo, say, Stop, type Session, type Site } from "../site.ts";
import { MONEY_PAGES, MONEY_WORDS } from "../money-guard.ts";
import { readAccounts } from "./common.ts";
import type { Locator, Page } from "playwright-core";

interface Doc {
  documentId: string;
  date: string;
}

const summary = 'tduf-balance-summary[role="table"]';
const accountRow = 'tduf-balance-summary-account-row-content [role="row"]';
const offer = /offer|special|pre-approved|did you know|limited time/i;
const radar = 'ezw-radar-container [role="dialog"]';

// The card page's Download, and the Download inside the dialog it opens, load this
// address in the same tab. The owner said yes to both, once per run.
const CARD_PAGE = /^https:\/\/easyweb\.td\.com\/waw\/webui\/acct\//;
const CARD_DOWNLOAD = /^https:\/\/easyweb\.td\.com\/waw\/ezw\/servlet\/(?:ca\.td\.)?OCATransferInServlet(?:\?[^#]*)?$/;
const AMOUNT = /amount/i;
const PARTY = /^\s*(?:from|to)(?:\s+account)?\b/i;

/** Any visible sign of a transfer or payment form: an amount field, a from or to
 * that is not a date, or a money word on a submit or dialog button. Undefined: the page
 * moved while it was read. */
async function movesMoney(p: Page): Promise<boolean | undefined> {
  try {
    for (const frame of p.frames()) {
      const amounts = frame.getByLabel(AMOUNT).or(frame.locator('input[name*="amount" i]'));
      if (await amounts.locator("visible=true").count()) return true;
      // "From date" and "To date" are a download choice; a from or to account is not.
      const party = await frame.getByLabel(PARTY).locator("visible=true").evaluateAll((all) => all.some((el) => {
        const e = el as HTMLInputElement;
        const hints = `${e.labels?.[0]?.textContent ?? ""} ${e.getAttribute("aria-label") ?? ""} ${e.name ?? ""} ${e.id} ${e.placeholder ?? ""}`;
        return /account/i.test(hints) || !(e.type === "date" || /date|mm\W?dd|dd\W?mm|yyyy/i.test(hints));
      }));
      if (party) return true;
      const buttons = frame.locator('input[type=submit], button[type=submit], form button:not([type=button]), [role="dialog"] button').locator("visible=true");
      const names = await buttons.evaluateAll((all) =>
        all.map((b) => `${(b as HTMLElement).innerText || (b as HTMLInputElement).value || ""} ${b.getAttribute("aria-label") ?? ""}`));
      if (names.some((n) => MONEY_WORDS.test(n))) return true;
    }
    return false;
  } catch {
    return undefined;
  }
}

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
      // A card here is a size only: this page's sign did not say owed or credit (live run,
      // 2026-12-23), so the download's sign decides, as in `readAccounts`.
      s.balance(lastFour(cells[0]), kind, cents, kind !== "card");
    } catch {
      throw new Stop("drift", "read balances");
    }
  }
}

const noStatements = (p: Page) => p.getByText(/^no statements or documents to display$/i).first();

// Previous account rows can stay visible while the selected account loads.
async function downloadStatement(s: Session, i: number, digits: string) {
  const p = s.page;
  const rows = p.locator("tbody tr[mat-row]").filter({ visible: true })
    .filter({ has: p.locator("td:last-child", { hasText: /^\s*Statement\s*$/i }) });
  const end = Date.now() + s.opts.stepMs;
  let newest: { date: string; day: number } | undefined;
  while (Date.now() < end) {
    const table = await rows.evaluateAll((all) => all.map((row) =>
      Array.from((row as HTMLTableRowElement).cells, (cell) => cell.innerText.trim())));
    if (!table.length && await noStatements(p).isVisible()) return;
    const dates = table.flatMap((cells) => {
      // A bank includes the branch and full number. A card gives only the suffix.
      const suffix = cells[1]?.match(/_(?:\d{4}-\d{3})?(\d{4})_/)?.[1];
      if (cells.length !== 4 || !suffix) throw new Stop("drift", s.current);
      if (suffix !== digits) return [];
      const match = /^(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sept?|Oct|Nov|Dec) (\d{1,2}), \d{4}$/i.exec(cells[0]);
      const day = Date.parse(`${cells[0]} UTC`);
      // Date.parse rolls an invalid day into the following month.
      if (!match || new Date(day).getUTCDate() !== Number(match[1])) throw new Stop("drift", s.current);
      return [{ date: cells[0], day }];
    }).sort((a, b) => b.day - a.day);
    newest = dates[0];
    if (newest && newest.day === dates[1]?.day) throw new Stop("drift", s.current);
    if (newest) break;
    await p.waitForTimeout(100);
  }
  if (!newest) {
    s.notes.push("no statement row matched the selected account");
    throw new Stop("drift", s.current);
  }
  const { date, day } = newest;
  // The button can still give the previous PDF until the new viewer loads.
  const viewer = p.locator('[role="dialog"] embed[src^="blob:"]');
  await viewer.waitFor({ state: "detached", timeout: s.opts.stepMs });
  // The table can reorder during the wait. Resolve the account and date at click time.
  const selected = rows
    .filter({ has: p.locator("td:nth-child(2)", { hasText: new RegExp(`_(?:\\d{4}-\\d{3})?${digits}_`) }) })
    .filter({ has: p.locator("td:first-child", { hasText: new RegExp(`^\\s*${date}\\s*$`) }) });
  try {
    if (await selected.count() !== 1) throw new Stop("drift", s.current);
    await s.click(selected);
  } catch (e) {
    // Never include this locator's account digits in timeout diagnostics.
    throw s.classify(e);
  }
  await s.see(viewer);
  const overlay = p.getByRole("dialog").filter({ has: p.locator('embed[src^="blob:"]') });
  const close = overlay.getByRole("button", { name: /^close overlay$/i });
  await s.see(close);
  const download = overlay.locator('button[aria-label="Download"]').filter({ visible: true });
  await s.see(download);
  if (await download.count() !== 1) throw new Stop("drift", s.current);
  await s.download(`statement-${i + 1}-${new Date(day).toISOString().slice(0, 10)}`, "pdf", () => s.click(download));
  await s.click(close);
  await close.waitFor({ state: "hidden", timeout: s.opts.stepMs });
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
  // A transfer address. Only the one-time pass of our own card Download opens it.
  moneyPages: new RegExp(`OCATransferInServlet|${MONEY_PAGES.source}`, "i"),
  async run(s) {
    const p = s.page;
    await s.step("read balances", async () => {
      // The address alone can count as signed in before the rows are drawn.
      const drawn = p.locator(`${summary} ${accountRow}`).or(p.getByRole("table", { name: /banking/i }));
      await s.see(drawn).catch(async (e) => {
        if (!(e instanceof Error && e.name === "TimeoutError")) throw e;
        // TD can go empty right after the sign-in and stay so (seen 2026-12-23): load it once more.
        // A session that ended shows its sign-in page now, and the run waits for the person.
        await p.goto(td.home!, { timeout: s.opts.stepMs });
        await s.see(drawn);
      });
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
      // The panel can stay open after the file and cover the account links, or
      // close by itself. Neither is a reason to skip the accounts: a panel that
      // stays becomes one named gap per account it covers.
      const close = dialog.getByRole("button", { name: /^close$/i }).locator("visible=true").first();
      if (await close.isVisible().catch(() => false)) {
        await s.click(close, 3000).catch((e) => {
          if (e instanceof Stop && (e.reason === "blocked" || e.reason === "money-page")) throw e;
        });
        await dialog.first().waitFor({ state: "hidden", timeout: Math.min(s.opts.stepMs, 10_000) }).catch(() => {});
      }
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
    // Each account's last 4, read while the overview shows. A skipped account is marked
    // in the balances file, so the engine can name it. The digits go nowhere else.
    const lasts: (string | undefined)[] = [];
    for (const row of await links.all()) {
      lasts.push(await row.getByRole("cell").first().innerText().then(lastFour).catch(() => undefined));
    }
    const skipped = (i: number) => {
      const balance = s.balances.find((b) => b.key === lasts[i]);
      if (balance) Object.assign(balance, { skipped: true });
    };
    // Back to My Accounts: the link that shows (the page has hidden copies), else its address.
    const overview = async () => {
      const back = p.getByRole("link", { name: /^my accounts$/i }).locator("visible=true").first();
      const clicked = await back.waitFor({ timeout: 5000 }).then(() => s.click(back, 5000)).then(() => true, (e) => {
        if (e instanceof Stop && (e.reason === "blocked" || e.reason === "money-page")) throw e;
        return false;
      });
      // The header logo has the link's name and may go nowhere: trust the rows, not the click.
      const there = clicked && (await rows.waitFor({ timeout: 5000 }).then(() => true, () => false));
      if (!there) await p.goto(home, { timeout: s.opts.stepMs });
      await s.see(rows);
    };
    /** Picks the period and Quicken in TD's download dialog, saves, closes it. */
    const fromDialog = async (i: number, dialog: Locator, asked: () => void, saved: () => void, card?: () => Promise<void>) => {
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
      asked();
      const press = () => s.click(dialog.getByRole("button", { name: /^download$/i }));
      // The card page's dialog starts its file from the transfer form's address too (live run
      // 2026-12-23; the owner said yes to this button that day). Same single pass per run.
      await s.download(`activity-${i + 1}`, "qfx", !card || s.passSpent || !CARD_PAGE.test(p.url()) ? press : async () => {
        if ((await movesMoney(p)) !== false) throw new Stop("drift", s.current);
        await s.onePass(CARD_PAGE, CARD_DOWNLOAD, async () => {
          await press();
          const end = Date.now() + Math.min(s.opts.stepMs, 10_000);
          while (!s.passSpent && Date.now() < end) await p.waitForTimeout(100);
        });
      });
      // The panel stays open after a download and covers My Accounts.
      saved();
      // A card goes back by address: nothing more is clicked where a pass was used.
      if (card) return card();
      await s.click(dialog.getByRole("button", { name: /^close$/i }));
      await overview();
    };
    // The card page's dialogs include one that pays the balance: only the one
    // with the period or format choice is ours.
    const choice = () => p.getByRole("dialog")
      .filter({ has: p.getByRole("combobox", { name: /select period|download format/i }) }).first();
    /** The card's rows since the last statement, through the page's own Download.
     * Anything but a file or the known dialog: click nothing, name the gap. */
    const cardRows = async (i: number) => {
      // Back by address: nothing is clicked on a page we do not know.
      const leave = async () => {
        await p.goto(home, { timeout: s.opts.stepMs });
        await s.see(rows);
      };
      const gap = async (why: string) => {
        s.gaps.push(`download activity ${i + 1}`);
        skipped(i);
        say("td", `card rows since the last statement: not fetched (${why})`, false);
        await s.outline(`download activity ${i + 1}`).catch(() => {});
        await leave();
      };
      const button = p.locator("ezw-cc-print-download").getByRole("button", { name: /download/i });
      const shown = await button.first().waitFor({ state: "visible", timeout: Math.min(s.opts.stepMs, 10_000) }).then(() => true, () => false);
      if (!shown || (await button.count()) !== 1) return gap("the card page has no single Download button we know");
      // Once per run (decision 0022): a later card is exported by hand.
      if (s.passSpent) return gap("this run already used its one pass to TD's file page");
      let bytes: Buffer | undefined;
      let known = false;
      const off = s.fileSource.on((file) => void file.then((b) => {
        bytes ??= b;
        s.disarm();
      }, () => {}));
      try {
        // Armed only now, for the click: a load the card page starts by itself
        // stays blocked. Dropped before a choice in a dialog is clicked.
        await s.onePass(CARD_PAGE, CARD_DOWNLOAD, async () => {
          await s.click(button);
          const end = Date.now() + s.opts.stepMs;
          while (!bytes && Date.now() < end) {
            await p.waitForTimeout(500);
            const money = await movesMoney(p);
            if (money) break;
            if (money === false && (await choice().isVisible().catch(() => false))) {
              s.disarm();
              // A form can finish drawing after its dialog: look once more.
              await p.waitForTimeout(500);
              known = (await movesMoney(p)) === false;
              break;
            }
          }
        });
      } finally {
        off();
      }
      if (bytes && looksLike("qfx", bytes)) {
        await s.save(`activity-${i + 1}`, "qfx", bytes);
        return leave();
      }
      if (!known) return gap("TD's Download led to a page the script does not know");
      await fromDialog(i, choice(), () => {}, () => {}, leave);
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
          // It can also stay on the hand-over address and show the card page in a frame
          // (seen 2026-12-23): open that same card page as the tab's own page.
          const end = Date.now() + s.opts.stepMs;
          while (!CARD_PAGE.test(p.url())) {
            const framed = p.frames().find((f) => f !== p.mainFrame() && CARD_PAGE.test(f.url()));
            if (framed) {
              await p.goto(framed.url(), { timeout: s.opts.stepMs });
              break;
            }
            // TD can ask for an account type instead of opening the card.
            // Choosing or confirming a setting belongs to the owner.
            for (const frame of p.frames()) {
              const prompt = frame.locator("select").filter({
                has: frame.locator("option", { hasText: /^select an account type$/i }),
              });
              if (await prompt.first().isVisible().catch(() => false)) {
                throw new Stop("drift", `account type prompt ${i + 1}`);
              }
            }
            if (Date.now() > end) throw new Stop("drift", s.current);
            await p.waitForTimeout(250);
          }
        }
        if (CARD_PAGE.test(p.url())) {
          await cardRows(i);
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
        const dialog = choice();
        await s.see(dialog);
        await fromDialog(i, dialog, () => (asked = true), () => (saved = true));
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
        // Something lying over one account's controls costs that account only. A
        // dialog nobody listed still stops the run (`unknownPopup`).
        const cause = e instanceof Stop && e.reason === "unknown-popup" && !s.unknownPopup ? new Stop("drift", e.step) : e;
        const step = cause instanceof Stop ? cause.step : s.current;
        if (!s.skip(step, cause)) throw cause;
        skipped(i);
        say("td", `skipped ${step} (${(cause as Stop).reason}); the other accounts continue`, false);
        await s.outline(step).catch(() => {});
        // Back to the overview once; if that fails too, stop trying more accounts.
        const back = p.locator(`${summary} ${accountRow}`).first();
        if (!(await back.isVisible().catch(() => false))) {
          await p.goto(home, { timeout: s.opts.stepMs }).catch(() => {});
          if (!(await back.waitFor({ state: "visible", timeout: s.opts.stepMs }).then(() => true, () => false))) {
            for (let j = i + 1; j < accountCount; j++) skipped(j);
            break;
          }
        }
      }
    }
    if (!s.opts.monthly) return;
    const picker = p.locator('mat-select[role="combobox"]').filter({ visible: true }).first();
    const options = p.locator('mat-option[role="option"]').filter({ visible: true });
    const openDocuments = async () => {
      const documents = p.getByText(/^statements\s*&\s*documents$/i).locator("visible=true");
      // Check the link or button's own label too when its text is in a span.
      const control = p.locator('a, button, [role="link"], [role="button"]').filter({ has: documents });
      await s.click(control.or(documents));
      await s.see(p.getByRole("heading", { name: /^statements and documents$/i }));
      await s.see(picker.filter({ hasText: /select an account/i }));
    };
    const accounts = await s.step("list statement accounts", async () => {
      const statements = p.getByRole("link", { name: /statements/i }).and(p.locator('a[href*="accountKey="]'));
      // My Accounts has one picker instead of a statement link for each account.
      if (!(await statements.count())) {
        await openDocuments();
        await s.click(picker);
        await s.see(options);
        const digits = new Set<string>();
        for (const name of await options.allInnerTexts()) {
          const last = name.trim().match(/\d{4}$/)?.[0];
          if (!last || digits.has(last)) throw new Stop("drift", s.current);
          digits.add(last);
        }
        if (!digits.size) throw new Stop("drift", s.current);
        return [...digits].map((last) => ({ last }));
      }
      const hrefs = await statements.evaluateAll((as) =>
        as.map((a) => (a as HTMLAnchorElement).href),
      );
      const out = hrefs.map((h) => new URL(h).searchParams.get("accountKey")).filter((k): k is string => !!k);
      if (out.length === 0) throw new Stop("drift", s.current);
      return [...new Set(out)].map((key) => ({ key }));
    });
    const year = s.opts.today.slice(0, 4);
    for (const [i, account] of accounts.entries()) {
      await s.step(`statements for account ${i + 1}`, async () => {
        if ("last" in account) {
          if (i) {
            // The empty message has no account number. Never reuse it for the next account.
            if (await noStatements(p).isVisible()) {
              await p.goto(home, { timeout: s.opts.stepMs });
              await openDocuments();
            }
            await s.click(picker);
          }
          const option = options.nth(i);
          await s.see(option);
          if (!(await option.innerText()).trim().endsWith(account.last)) throw new Stop("drift", s.current);
          await s.click(option);
          return downloadStatement(s, i, account.last);
        }
        const { key } = account;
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
