import { html, PDF, type Files } from "../../helpers.ts";

/** The member site as seen 2026-12-22: a home page with "Workplace investments",
 * a "Manage plan" menu, the plan page with tabs, a card whose heading opens the
 * transaction history, and a documents list. Structure and control names only. */
export function sunlife(opts: { total?: boolean; rowLink?: boolean; fr?: boolean; prefs?: boolean; parked?: boolean; unknown?: boolean; flash?: boolean; slowClose?: boolean; plainTable?: boolean; error?: "once" | "always"; idle?: boolean } = {}): Files {
  const h = "www.sunnet.sunlife.com";
  const row = (d: string, fund: string) =>
    `<tr><td>${d}</td><td>Group RRSP</td><td><strong>Contribution</strong><div>${fund}</div><div>1.5 units at $10.00</div></td><td>$15.00</td></tr>`;
  // The real French page signs in by address (https only), which fixtures cannot use: the English
  // heading stays so a French run can start.
  const fr = opts.fr;
  const money = (v: string) => (fr ? v.replace("$", "").replace(",", " ").replace(".", ",") + " $" : v);
  const home = html(
    `<h1>Workplace investments</h1>
    ${opts.total ? `` : ""}
    <button type="button" aria-expanded="false" onclick="document.getElementById('m').hidden=!document.getElementById('m').hidden">${fr ? "Gérer le régime" : "Manage plan"}</button>
    <ul id="m" hidden><li><a href="/documents.html">${fr ? "Voir les documents" : "View documents"}</a></li><li><a href="/beneficiaries.html">Manage beneficiaries</a></li></ul>
    <a href="/plan.html">${fr ? "Régime enregistré d'épargne-retraite (REER)" : "Registered Retirement Savings Plan (RRSP)"}</a><span>${money("$12,300.00")}</span>${opts.total !== false ? `<span>${fr ? "Solde total" : "Total balance"}</span><span>${money("$12,345.67")}</span>` : ""}`,
  );
  // The bank's own error page (plain bold text, no heading role: seen live 2026-12-23), shown by the start address: once, or on every load.
  const errorHome = (o: "once" | "always") =>
    html(opts.idle ? `<h1>Session inactivity</h1><p>For security reasons, you have been signed out of your session due to 18 minutes of inactivity.</p>` : `<p><b>Sorry, we cannot process your request</b></p>`, `if (${o === "once" ? "sessionStorage.e" : "false"}) location.replace('/client-investment-portfolio'); else sessionStorage.e = 1;`);
  return {
    [`${h}/signin/mysunlife/home.wca.html`]: opts.error ? errorHome(opts.error) : home,
    [`${h}/client-investment-portfolio.html`]: home,
    [`${h}/plan.html`]: html(
      `<h1>${fr ? "Régime enregistré d'épargne-retraite (REER)" : "Registered Retirement Savings Plan (RRSP)"}</h1><a href="/change-investments.html">Change investments</a><a href="/beneficiaries.html">Manage beneficiaries</a>
      <div role="tablist"><button role="tab" aria-selected="true">Overview</button>
      <button role="tab" aria-selected="false" onclick="document.getElementById('t').hidden=false">Transactions</button><button role="tab" aria-selected="false">Investments</button></div>
      <div id="t" hidden><h2>${fr ? "Gérez vos transactions" : "Manage your Transactions"}</h2><div onclick="location.href='/GRS_MBR/wca/transHistoryDetails.html'"><h3>${fr ? "Historique des transactions" : "View transaction history"}</h3></div></div>`,
    ),
    [`${h}/GRS_MBR/wca/transHistoryDetails.html`]: html(
      `<nav><a href="/client-investment-portfolio.html">Home</a><a href="/plan.html">Plan overview</a><a href="/put-money-in.html">Put money in</a><a href="/documents.html">Documents</a></nav>
      ${opts.prefs ? `<div role="dialog" aria-label="Manage preferences" id="pp"><h2>Manage preferences</h2><button type="button" aria-label="Close" onclick="document.getElementById('pp').hidden=true">x</button><button type="button" onclick="location.href='/confirmed.html'">Confirm my choices</button></div>` : ""}
      <h1>View transaction history</h1><a href="#d">Summary</a><a href="#d">Details</a>
      ${opts.flash ? `<div role="dialog" aria-label="Session" id="fl"><h2>Session</h2><button type="button">Stay</button></div><script>setTimeout(() => (document.getElementById("fl").style.display = "none"), 1500)</script>` : ""}
      ${opts.slowClose ? `<div role="dialog" aria-label="Manage preferences" id="sc"><h2>Manage preferences</h2><button type="button" aria-label="Close" id="scb">x</button></div><script>setTimeout(() => (document.getElementById("scb").onclick = () => (document.getElementById("sc").hidden = true)), 1500)</script>` : ""}
      ${opts.unknown ? `<div role="dialog" aria-label="New terms"><h2>New terms</h2><button type="button">Agree</button></div>` : ""}
      ${opts.parked ? `<div role="dialog" aria-label="Manage preferences" style="position:fixed;top:-3000px;left:0"><h2>Manage preferences</h2><button type="button" aria-label="Close">x</button></div>` : ""}
      <table ${opts.plainTable ? "" : 'class="transHistActivityDetail" '}id="d"><tr><th>Date</th><th>Plan</th><th>Activity/Description</th><th>Amount</th></tr>
      ${row("02 Nov 2026", "CANARY-PAYEE Balanced Fund")}${row("01 Oct 2026", "Index Fund")}</table>`,
    ),
    [`${h}/confirmed.html`]: html(`<h1>Choices saved CANARY-PAGE</h1>`),
    [`${h}/documents.html`]: html(
      `<h1>Documents</h1><a href="/documents.html">Statements</a><a href="/documents.html">Tax slips</a><table><tr><th>Date added</th><th>Name</th><th>Type</th></tr>
      <tr><td>01 Dec 2026</td><td>${opts.rowLink === false ? "CANARY-DOC November" : '<a href="/st-nov.pdf">CANARY-DOC November</a>'}</td><td>Statements</td></tr>
      <tr><td>01 Nov 2026</td><td>${opts.rowLink === false ? "CANARY-DOC October" : '<a href="/st-nov.pdf">CANARY-DOC October</a>'}</td><td>Statements</td></tr></table>`,
    ),
    [`${h}/st-nov.pdf`]: PDF,
    [`${h}/put-money-in.html`]: "<!doctype html><html><body><p>CANARY-PUT-MONEY-IN</p></body></html>",
    [`${h}/change-investments.html`]: "<!doctype html><html><body><p>CANARY-CHANGE-INVESTMENTS</p></body></html>",
  };
}
