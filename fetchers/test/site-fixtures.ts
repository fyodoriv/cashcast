// Synthetic copies of each site's pages, built from the steps in
// connectors/playbooks/<service>.md. Every value is made up; canaries mark
// the strings that must never leave the inbox and balance files.

import { accounts, CSV, field, html, PDF, promoDialog, qfx, XLSX, zip, type Files } from "./helpers.ts";

const b64 = PDF.toString("base64");
const reveal = (id: string) => `document.getElementById('${id}').hidden=false`;
const TRUSTED = `document.querySelectorAll("a[data-trusted]").forEach((a) => a.addEventListener("click", (e) => { if (!e.isTrusted) e.preventDefault(); }));`;

export function cibc(downloadDelayMs = 0): Files {
  const h = "www.cibconline.cibc.com";
  return {
    [`${h}/index.html`]: html(
      `<h1>My Accounts</h1>${promoDialog("Special offer for you")}
      ${accounts("Bank accounts", [["Chequing CANARY-ACCOUNT 01-23456 7890", "$1,000.00"]])}
      ${accounts("Credit cards", [["Dividend Visa 4500 **** **** 1234", "$50.25"]])}
      <a href="/download.html">Download transactions</a>`,
    ),
    [`${h}/download.html`]: html(
      `<h1>Download transactions</h1>
      ${field("Account", `<select><option value="">Choose</option><option value="a1">Chequing</option><option value="a2">Visa</option></select>`, "acct")}
      ${field("From", `<input>`, "from")}${field("To", `<input>`, "to")}
      ${field("Format", `<select><option>CSV</option><option>Quicken (QFX)</option></select>`, "fmt")}
      <button type="button" id="dl">Download</button>`,
      `document.getElementById("dl").onclick = async () => {
        if (document.getElementById("fmt").value !== "Quicken (QFX)" || !document.getElementById("from").value) return;
        if (${downloadDelayMs}) await new Promise(resolve => setTimeout(resolve, ${downloadDelayMs}));
        location.href = "/export-" + document.getElementById("acct").value + ".qfx";
      };`,
    ),
    [`${h}/export-a1.qfx`]: qfx("7890"),
    [`${h}/export-a2.qfx`]: qfx("1234"),
  };
}

export function td(summary = false): Files {
  const h = "easyweb.td.com";
  const group = (title: string, label: string, amount: string) =>
    `<tduf-balance-summary role="table">
      <div role="row"><div role="cell">${title}</div><div role="cell">$9.99</div></div>
      <tduf-balance-summary-account-row-content><div role="row">
        <div role="cell"><a href="#">CANARY-ACCOUNT</a><span>${label}</span></div>
        <div role="cell">${amount}</div><div role="cell"></div>
      </div></tduf-balance-summary-account-row-content>
    </tduf-balance-summary>`;
  const overview = summary
    ? `<style>@media (max-width: 1300px) { body > button { display: none } }</style>
       <h1>My Accounts</h1>${group("Banking", "0000 0008901", "$2,000.00")}
       ${group("Credit cards", "0000 00** **** 4321", "-$75.10")}`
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
    [`${h}/waw/api/edelivery/estmt/documentlist.json`]: JSON.stringify({
      documents: [
        { documentId: "old", date: "2026-10-31" },
        { documentId: "new", date: "2026-11-30" },
      ],
    }),
    [`${h}/waw/api/edelivery/estmt/documentdetail.json`]: JSON.stringify({ content: b64 }),
  };
}

export function scotiabank(): Files {
  const h = "www.scotiaonline.scotiabank.com";
  const account = (n: number) =>
    html(
      `<h1>Account details</h1><a href="/">Accounts</a>
      <button type="button" onclick="${reveal("dl")}">Download transactions</button>
      <div role="dialog" aria-label="Download transactions" id="dl" hidden>
        ${field("Quicken (QFX)", `<input type="checkbox">`, "q")}
        <button type="button" onclick="if (document.getElementById('q').checked) location.href='/export-${n}.qfx'">Download</button>
      </div>`,
    );
  return {
    [`${h}/index.html`]: html(
      `<h1>Accounts</h1>
      ${accounts("Banking", [
        ["Preferred Package CANARY-ACCOUNT 12345 01234 56", "$10.00"],
        ["Momentum Savings 98765 00011 22", "$10.00"],
      ])}
      ${accounts("Credit cards", [["Scene+ Visa 4538 *** 6789", "-$20.00"]])}
      <a data-trusted href="/account-1.html?accountKey=S1">Open account Preferred Package</a>
      <a data-trusted href="/account-2.html?accountKey=S2">Open account Momentum Savings</a>
      <a href="/si.html">Smart Investor RRSP</a>`,
      TRUSTED,
    ),
    [`${h}/account-1.html`]: account(1),
    [`${h}/account-2.html`]: account(2),
    [`${h}/export-1.qfx`]: qfx("3456"),
    [`${h}/export-2.qfx`]: qfx("1122"),
    [`${h}/si.html`]: html(
      `<h1>Smart Investor</h1><a href="/">Accounts</a>
      <button type="button" onclick="${reveal("menu")}">More options</button>
      <div role="menu" id="menu" hidden><div role="menuitem" tabindex="0" onclick="${reveal("list")}">View statements</div></div>
      <div id="list" hidden><a href="#" id="st">Statement November 2026</a></div>`,
      `document.getElementById("st").onclick = (e) => { e.preventDefault();
        window.open(URL.createObjectURL(new Blob([new Uint8Array(${JSON.stringify([...PDF])})], { type: "application/pdf" }))); };`,
    ),
    "secure.scotiabank.com/my-accounts/api/statements.json": JSON.stringify([
      { key: "D1", documentDate: "2026-11-15" },
      { key: "D0", documentDate: "2026-10-15" },
    ]),
    "secure.scotiabank.com/my-accounts/api/statements/D1": PDF,
  };
}

export function wealthsimple(): Files {
  const h = "my.wealthsimple.com";
  const item = (name: string, value: string) =>
    `<li><h3>${name}</h3><span data-testid="account-balance">${value}</span></li>`;
  return {
    [`${h}/app/login.html`]: html(
      `<h1>Home</h1><ul aria-label="Accounts">
        ${item("Chequing 5678", "$300.00")}${item("Credit card 9012", "$40.00")}
        ${item("TFSA", "$1,000.00")}${item("TFSA CANARY-NAME", "$1.00")}${item("Crypto", "$2.00")}${item("Non-registered", "$5.00")}
      </ul><a href="/app/activity">Activity</a><a href="/app/documents">Documents</a>`,
    ),
    [`${h}/app/activity.html`]: html(
      `<h1>Activity</h1><a href="/app/documents">Documents</a><button type="button" onclick="${reveal("ex")}">Export</button>
      <div role="dialog" aria-label="Export activity" id="ex" hidden>
        ${field("All accounts", `<input type="checkbox">`, "all")}
        ${field("Chequing account", `<input type="checkbox">`, "c1")}
        ${field("TFSA account", `<input type="checkbox">`, "c2")}
        <button type="button" id="go">Download CSV</button>
      </div>`,
      `document.getElementById("go").onclick = () => {
        if (!document.getElementById("all").checked) return;
        // One CSV per account, built in the page (a routed request with a
        // download attribute is cancelled by Playwright, so fixtures use blobs).
        ["exp-1.csv", "exp-2.csv"].forEach((f, i) => setTimeout(() => {
          const a = document.createElement("a");
          a.href = URL.createObjectURL(new Blob([${JSON.stringify(CSV)}], { type: "text/csv" }));
          a.download = f; document.body.append(a); a.click();
        }, i * 200));
      };`,
    ),
    [`${h}/app/documents.html`]: html(
      `<h1>Documents</h1><table><thead><tr><th>Document</th><th>Get</th></tr></thead><tbody>
        <tr><td>Monthly statement November 2026</td><td><button type="button" onclick="location.href='/st-1.csv'">Download CSV</button></td></tr>
        <tr><td>Tax slip</td><td><button type="button">Download PDF</button></td></tr>
      </tbody></table>`,
    ),
    [`${h}/st-1.csv`]: CSV,
  };
}

export function sunlife(): Files {
  const h = "www.sunnet.sunlife.com";
  const row = (d: string, fund: string) =>
    `<tr><td>${d}</td><td>Group RRSP</td><td><strong>Contribution</strong><div>${fund}</div><div>1.5 units at $10.00</div></td><td>$15.00</td></tr>`;
  return {
    [`${h}/signin/mysunlife/home.wca.html`]: html(
      `<h1>My Financial Centre</h1><p data-testid="plan-total">$12,345.67</p><a href="/manage.html">Manage plan</a>`,
    ),
    [`${h}/manage.html`]: html(`<a href="/history.html">View transaction history</a>`),
    [`${h}/history.html`]: html(`<a href="/details.html">Details</a><a href="/statements.html">Statements</a>`),
    [`${h}/details.html`]: html(
      `<table class="transHistActivityDetail"><tr><th>Date</th><th>Plan</th><th>Description</th><th>Amount</th></tr>
      ${row("02 Nov 2026", "CANARY-PAYEE Balanced Fund")}${row("01 Oct 2026", "Index Fund")}</table>
      <a href="/statements.html">Statements</a>`,
    ),
    [`${h}/statements.html`]: html(`<h1>Statements</h1><a href="/st-nov.pdf">Statement for November 2026</a>`),
    [`${h}/st-nov.pdf`]: PDF,
  };
}

export function etrade(): Files {
  const h = "us.etrade.com";
  return {
    [`${h}/home.html`]: html(`<h1>Stock plan</h1><a href="/account.html">My account</a>`),
    [`${h}/account.html`]: html(`<a href="/bh.html">Benefit History</a>`),
    [`${h}/bh.html`]: html(
      `<button type="button" onclick="location.href='/bh.xlsx'">Download expanded</button><a href="/gl.html">Gains &amp; Losses</a>`,
    ),
    [`${h}/gl.html`]: html(
      `${field("Tax year", `<select><option>2025</option><option>2026</option></select>`, "y")}
      <button type="button" onclick="if (document.getElementById('y').value === '2026') location.href='/gl.xlsx'">Download</button>`,
    ),
    [`${h}/bh.xlsx`]: XLSX,
    [`${h}/gl.xlsx`]: XLSX,
    [`${h}/etx/pxy/accountdocs.html`]: html(
      `<div role="tablist"><button role="tab">Tax documents</button><button role="tab">Statements</button></div>
      ${field("Timeframe", `<select><option>Last 90 Days</option><option>Last 12 Months</option></select>`, "tf")}
      <button type="button">Apply</button>${field("Select all", `<input type="checkbox">`, "all")}
      <button type="button" onclick="if (document.getElementById('all').checked) location.href='/st.zip'">Download</button>`,
    ),
    [`${h}/st.zip`]: zip({ "ClientStatements/Stmt Oct.pdf": PDF, "ClientStatements/Stmt Nov.pdf": PDF }),
  };
}

export function casa(): Files {
  const h = "app.keys.casa";
  return {
    [`${h}/index.html`]: html(
      `<h1>Vaults</h1><p data-testid="vault-balance">0.12345678 BTC</p><a href="/reporting.html">Reporting &amp; Tax</a>`,
    ),
    [`${h}/reporting.html`]: html(
      `<button type="button" onclick="${reveal("tf")}">Accounting CSV</button>
      <div role="dialog" aria-label="Export time frame" id="tf" hidden>
        ${field("Last year", `<input type="radio" name="r">`, "r1")}${field("All time", `<input type="radio" name="r">`, "r2")}
        <button type="button" onclick="if (document.getElementById('r2').checked) location.href='/tx.csv'">OK</button>
      </div>`,
    ),
    [`${h}/tx.csv`]: CSV,
  };
}

export function paypal(): Files {
  const h = "www.paypal.com";
  return {
    [`${h}/signin.html`]: html(`<h1>Summary</h1><a href="/activity.html">Activity</a>`),
    [`${h}/activity.html`]: html(
      `<button type="button" onclick="${reveal("f")}">Download</button>
      <div id="f" hidden>${field("From", `<input>`, "from")}${field("To", `<input>`, "to")}
      ${field("Format", `<select><option>PDF</option><option>CSV</option></select>`, "fmt")}
      <button type="button" id="mk">Create report</button></div><div id="ready"></div>`,
      `document.getElementById("mk").onclick = () => setTimeout(() => {
        document.getElementById("ready").innerHTML = '<a href="/report.csv">Download report</a>';
      }, 500);`,
    ),
    [`${h}/report.csv`]: CSV,
  };
}
