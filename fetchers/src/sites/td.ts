// TD EasyWeb: balances from Accounts Overview, one QFX for every account
// from its Download icon, and (monthly) e-statements through the page's own
// statement list. connectors/playbooks/td.md describes the same steps by hand.

import { promo, type Site } from "../site.ts";
import { readAccounts } from "./common.ts";

interface Doc {
  documentId: string;
  date: string;
}

export const td: Site = {
  id: "td",
  start: "https://easyweb.td.com/",
  signedIn: (p) => p.getByRole("heading", { name: /^accounts overview$/i }),
  signIn: {
    username: (p) => p.getByLabel(/username or access card/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^login$/i }),
  },
  // A promotion shows after sign-in (seen 2026-12-06).
  popups: [promo(/offer|special|pre-approved|did you know|limited time/i)],
  dialogs: [/download/i],
  async run(s) {
    const p = s.page;
    await s.step("read balances", async () => {
      await readAccounts(s, p.getByRole("table", { name: /banking/i }), "bank", /^account$/i, /^balance$/i);
      await readAccounts(s, p.getByRole("table", { name: /credit cards/i }), "card", /^account$/i, /^balance$/i);
    });
    await s.step("download all accounts", async () => {
      await s.click(p.getByRole("button", { name: /^download$/i }));
      const dialog = p.getByRole("dialog", { name: /download/i });
      await s.see(dialog);
      await dialog.getByLabel(/quicken/i).check();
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
