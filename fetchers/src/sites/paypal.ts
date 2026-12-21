// PayPal: the activity CSV report (Activity > Download > Custom > CSV). The
// report builds for a while; the script waits for its Download link. The
// balance comes from the API (`bin/cashcast api balances paypal`). Sign-in may
// ask for the person's passkey or code in the window.

import { promo, type Site } from "../site.ts";
import { daysBefore } from "./common.ts";

export const paypal: Site = {
  id: "paypal",
  start: "https://www.paypal.com/signin",
  signedIn: (p) => p.getByRole("heading", { name: /^(home|summary)$/i }),
  // Seen 2026-12-21 on the owner's signed-in tab: www.paypal.com/myaccount/summary (no Home or Summary heading).
  signedInAddress: { host: "www.paypal.com", path: "/myaccount/" },
  signIn: {
    username: (p) => p.getByLabel(/^email or mobile number$/i),
    password: (p) => p.getByLabel(/^password$/i),
    submit: (p) => p.getByRole("button", { name: /^log in$/i }),
  },
  popups: [promo(/offer|new|try/i)],
  async run(s) {
    const p = s.page;
    await s.step("request report", async () => {
      await s.click(p.getByRole("link", { name: /^activity$/i }));
      await s.click(p.getByRole("button", { name: /^download$/i }));
      await p.getByLabel(/^from$/i).fill(daysBefore(s.opts.today, 90));
      await p.getByLabel(/^to$/i).fill(s.opts.today);
      await p.getByLabel(/^format$/i).selectOption({ label: "CSV" });
      await s.click(p.getByRole("button", { name: /^create report$/i }));
    });
    await s.step("download report", async () => {
      // Building a report takes a few minutes: wait for it as for the person.
      const link = p.getByRole("link", { name: /^download report$/i }).first();
      await link.waitFor({ state: "visible", timeout: s.opts.waitMs });
      await s.download("activity", "csv", () => link.click({ timeout: s.opts.stepMs }));
    });
  },
};
