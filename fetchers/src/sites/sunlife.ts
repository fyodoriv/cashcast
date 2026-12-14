// Sun Life (the member site at sunnet.sunlife.com): the transaction history
// CSV, built inside the page by connectors/scripts/sunlife-history.js (the same
// script an agent used to run), the plan value, and (monthly) the newest
// statement PDF. An SMS code goes to the person, who types it in the window.

import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { parseCents, promo, Stop, type Site } from "../site.ts";

const HISTORY = fileURLToPath(new URL("../../../connectors/scripts/sunlife-history.js", import.meta.url));

export const sunlife: Site = {
  id: "sunlife",
  start: "https://www.sunnet.sunlife.com/signin/mysunlife/home.wca",
  signedIn: (p) => p.getByRole("heading", { name: /^my financial centre|^welcome/i }),
  signIn: {
    username: (p) => p.getByLabel(/access id|username/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^sign in$/i }),
  },
  popups: [promo(/survey|feedback|new/i)],
  async run(s) {
    const p = s.page;
    await s.step("read plan value", async () => {
      const total = await s.see(p.getByTestId("plan-total"));
      let cents: number;
      try {
        cents = parseCents(await total.innerText());
      } catch {
        throw new Stop("drift", "read plan value");
      }
      s.balance("RRSP", "investment", cents);
    });
    await s.step("open transaction history", async () => {
      await s.click(p.getByRole("link", { name: /^manage plan$/i }));
      await s.click(p.getByRole("link", { name: /^view transaction history$/i }));
      await s.click(p.getByRole("link", { name: /^details$/i }));
      await s.see(p.locator("table.transHistActivityDetail"));
    });
    await s.step("build history", async () => {
      const script = await readFile(HISTORY, "utf8");
      await s.download("history", "csv", async () => {
        await p.evaluate(script);
      });
    });
    if (!s.opts.monthly) return;
    await s.step("statement", async () => {
      await s.click(p.getByRole("link", { name: /^statements$/i }));
      await s.see(p.getByRole("heading", { name: /^statements$/i }));
      // The list is newest first.
      await s.download("statement", "pdf", () => s.click(p.getByRole("link", { name: /^statement for /i }).first()));
    });
  },
};
