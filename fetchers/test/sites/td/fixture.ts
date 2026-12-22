import { accounts, field, html, PDF, promoDialog, qfx, reveal, type Files } from "../../helpers.ts";

export function td(summary = false): Files {
  const h = "easyweb.td.com";
  const group = (title: string, label: string, amount: string, href = "/da.html") =>
    `<tduf-balance-summary role="table">
      <div role="row"><div role="cell">${title}</div><div role="cell">$9.99</div></div>
      <tduf-balance-summary-account-row-content><div role="row">
        <div role="cell"><a href="${href}">CANARY-ACCOUNT</a><span>${label}</span></div>
        <div role="cell">${amount}</div><div role="cell"></div>
      </div></tduf-balance-summary-account-row-content>
    </tduf-balance-summary>`;
  const overview = summary
    ? `<style>@media (max-width: 1300px) { body > button { display: none } }</style>
       <h1>My Accounts</h1>${group("Banking ", "0000 0008901", "$2,000.00", "/empty.html")}
       ${group("Credit Cards ", "0000 00** **** 4321", "-$75.10", "/card.html")}`
    : `<h1>Accounts overview</h1>${promoDialog("Did you know?")}
      ${accounts("Banking", [["TD Every Day Chequing 1234-5678901", "$2,000.00"]])}
      ${accounts("Credit cards", [["TD Cash Back Visa 4520 xxxx xxxx 4321", "$75.10"]])}`;
  return {
    [`${h}/index.html`]: html(
      `${overview}
      <a href="/st?accountKey=K1">View statements</a><a href="/st?accountKey=K2">View statements</a>
      <button type="button" onclick="${reveal("dl")}">Download</button>
      <div role="dialog" aria-label="Download transactions" id="dl" hidden>
        ${field("Quicken (QFX)", `<input type="checkbox">`, "q")}
        <button type="button" onclick="if (document.getElementById('q').checked) location.href='/all.qfx'">Download</button>
      </div>`,
    ),
    [`${h}/all.qfx`]: qfx("8901"),
    // Account Activity: rows since the last statement come from here (seen 2026-12-21).
    [`${h}/da.html`]: html(
      // The header logo carries the same name and comes first, but goes nowhere (seen live).
      `<a href="#" aria-label="My Accounts">Logo</a>
      <a href="/index.html">My Accounts</a><a href="#">Filter by date range</a>
      <button type="button" onclick="${reveal("dd")}">Download</button>
      <div role="dialog" id="dd" hidden style="position:fixed;inset:0;background:#fff;z-index:9">
        <button type="button" onclick="this.parentElement.hidden=true">Close</button>
        <div role="combobox" aria-label="Select Download Format" tabindex="0" onclick="document.getElementById('o').hidden=false">Select</div>
        <div id="o" hidden><div role="option" onclick="window.q=1;this.parentElement.hidden=true">Quicken</div></div>
        <button type="button" onclick="if (window.q) location.href='/act.qfx'">Download</button>
      </div>`,
    ),
    // An account with no activity shows no Download button (seen 2026-12-21).
    [`${h}/empty.html`]: html(`<a href="/index.html">My Accounts</a><p>No transactions found</p>`),
    // A card has no date-range link: its download asks for a statement period first (seen 2026-12-21).
    [`${h}/card.html`]: html(
      `<a href="/index.html">My Accounts</a><p>Since last statement</p>
      <button type="button" onclick="${reveal("cd")}">Download</button>
      <div role="dialog" id="cd" hidden style="position:fixed;inset:0;background:#fff;z-index:9">
        <button type="button" onclick="this.parentElement.hidden=true">Close</button>
        <div role="combobox" aria-label="Select Period" tabindex="0" onclick="document.getElementById('po').hidden=false">Select</div>
        <div id="po" hidden><div role="option" onclick="window.p=1;this.parentElement.hidden=true">to today (Since last statement)</div><div role="option">Last statement</div></div>
        <div role="combobox" aria-label="Select Download Format" tabindex="0" onclick="document.getElementById('o').hidden=false">Select</div>
        <div id="o" hidden><div role="option" onclick="window.q=1;this.parentElement.hidden=true">Quicken</div></div>
        <button type="button" onclick="if (window.q && window.p) location.href='/act.qfx'">Download</button>
      </div>`,
    ),
    [`${h}/act.qfx`]: qfx("8901"),
    [`${h}/waw/api/edelivery/estmt/documentlist.json`]: JSON.stringify({
      documents: [
        { documentId: "old", date: "2026-10-31" },
        { documentId: "new", date: "2026-11-30" },
      ],
    }),
    [`${h}/waw/api/edelivery/estmt/documentdetail.json`]: JSON.stringify({ content: PDF.toString("base64") }),
  };
}
