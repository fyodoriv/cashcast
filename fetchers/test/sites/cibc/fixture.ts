import { accounts, field, html, promoDialog, qfx, type Files } from "../../helpers.ts";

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

// A linked heading and its number share one column. Only the next column holds the amount.
export function compactRow(title: string, number: string, value: string): string {
  return `<div><div><div>
    <div><div><div><div><h3><a href="/account"><span>${title}</span></a></h3></div><span>${number}</span></div></div></div>
    <div>${value}</div>
  </div><img hidden></div><div><a href="/actions">More options</a></div></div>`;
}
