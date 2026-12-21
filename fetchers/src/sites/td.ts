// TD EasyWeb: balances from Accounts Overview, one QFX for every account
// from its Download icon, and (monthly) e-statements through the page's own
// statement list. connectors/playbooks/td.md describes the same steps by hand.

import { DECLINE, lastFour, parseCents, promo, Stop, type Session, type Site } from "../site.ts";
import { readAccounts } from "./common.ts";

interface Doc {
  documentId: string;
  date: string;
}

const summary = 'tduf-balance-summary[role="table"]';
const accountRow = 'tduf-balance-summary-account-row-content [role="row"]';
const offer = /offer|special|pre-approved|did you know|limited time/i;
const SHUT = /^(close|no thanks|not now|dismiss|got it)$/i;
const OTHER_BUTTON = /^(?!(?:close|no thanks|not now|dismiss|got it)$)/i;
const FORM_FIELD = "input, select, textarea, [role=switch], [role=checkbox], [role=radio], [role=combobox], [role=textbox]";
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
  }, {
    // Seen 2026-12-20: notices with no usable name. Close one only when its text
    // reads like an offer and it holds nothing but plain close buttons: no form
    // field, no Accept or Continue. Any other text stops the run (or goes to the
    // local pop-up reader).
    find: (p) => p.getByRole("alertdialog")
      .filter({ hasText: offer })
      .filter({ has: p.getByRole("button", { name: SHUT }) })
      .filter({ hasNot: p.locator(FORM_FIELD) })
      .filter({ hasNot: p.getByRole("button", { name: OTHER_BUTTON }) })
      .first(),
    close: (p) => p.getByRole("alertdialog").getByRole("button", { name: SHUT }),
  }],
  dialogs: [/download/i],
  async run(s) {
    const p = s.page;
    await s.step("read balances", async () => {
      if (await p.locator(`${summary} ${accountRow}`).first().isVisible()) {
        await readSummary(s, /^banking$/i, "bank");
        await readSummary(s, /^credit cards$/i, "card");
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
