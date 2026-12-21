// Casa: the accounting CSV from Reporting & Tax, and the vault's BTC amount
// (no addresses, no keys). Casa has no API (connectors/playbooks/casa.md).

import { parseSats, promo, Stop, type Site } from "../site.ts";

export const casa: Site = {
  id: "casa",
  start: "https://app.keys.casa/",
  signedIn: (p) => p.getByRole("heading", { name: /^(vaults?|home)$/i }),
  signIn: {
    username: (p) => p.getByLabel(/^email$/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^(sign|log) in$/i }),
  },
  popups: [promo(/new|update|offer/i)],
  dialogs: [/time frame|export/i],
  async run(s) {
    const p = s.page;
    await s.step("read vault", async () => {
      const total = p.getByTestId("vault-balance");
      const count = await total.count();
      if (!count && await p.getByRole("heading", { name: /^vaults?$/i }).isVisible()
          && await p.getByRole("link", { name: /^reporting (&|and) tax$/i }).isVisible()) return;
      if (count > 1) throw new Stop("drift", "read vault");
      const amount = await s.see(total);
      let sats: number;
      try {
        sats = parseSats(await amount.innerText());
      } catch {
        throw new Stop("drift", "read vault");
      }
      s.balance("BTC", "crypto", sats);
    });
    await s.step("accounting csv", async () => {
      await s.click(p.getByRole("link", { name: /^reporting (&|and) tax$/i }));
      await s.click(p.getByRole("button", { name: /^accounting csv$/i }));
      const dialog = p.getByRole("dialog", { name: /time frame|export/i });
      await s.see(dialog);
      await dialog.getByLabel(/^all time$/i).check();
      await s.download("transactions", "csv", () => s.click(dialog.getByRole("button", { name: /^ok$/i })));
    });
  },
};
