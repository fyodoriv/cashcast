// Synthetic copy of the Wealthsimple layout seen live on 2026-12-22 (structure and
// control names only; every name, amount and account here is invented).
import { CSV, html, type Files } from "../../helpers.ts";

const H = "my.wealthsimple.com";

export interface Layout {
  /** Under Spend and Save: name and amount of each account link. */
  spend?: [string, string][];
  /** Under Investments: a group (type button, then its accounts) or, with no label, a stand-alone account. */
  groups?: { label: string; accounts: [string, string][] }[];
  /** Activity dialog: account checkboxes, and how many files the download gives. */
  dialogAccounts?: string[];
  files?: number;
  /** The CSV each download holds, in the order the site gives them (default: card, then chequing). */
  exports?: ("chequing" | "card" | "other")[];
  /** Statement groups, newest first: a header text and one account row each. */
  statements?: { header: string; rows: string[] }[];
  /** Last digits shown on the Chequing and card pages. */
  digits?: string[];
  /** Put the month in each row, not in a header. */
  monthInRow?: boolean;
}

const nav = `<nav>
  <a role="menuitem" href="/app/home" aria-label="Home">Home</a>
  <a role="menuitem" href="/app/activity" aria-label="Activity">Activity</a>
  <a role="menuitem" href="/app/transfer" aria-label="Move money">Move money</a>
</nav>
<button type="button" aria-label="Profile menu" onclick="document.getElementById('pm').hidden=false">Me</button>
<div role="menu" id="pm" hidden>
  <a role="menuitem" href="/app/docs">Documents</a>
  <button type="button" role="menuitem">Settings</button>
  <button type="button" role="menuitem">Log out</button>
</div>`;

/** The three Activity CSV layouts (columns as the engine reads them; all values invented). */
const EXPORTS = (bank: string) => ({
  chequing: `transaction_date,account_number,transaction_type,status,amount,currency\n2026-12-01,XXXX${bank},Spend,settled,-1.00,CAD\n`,
  card: `transaction_date,transaction_type,status,merchant,amount,currency,category\n2026-12-01,Purchase,settled,CANARY-PAYEE,-1.00,CAD,Food\n`,
  other: `transaction_date,account_number,transaction_type,status,amount,currency\n2026-12-01,XXXX0000,Spend,settled,-1.00,CAD\n`,
});

/** Script text that downloads one CSV after `delay` ms (a blob: Playwright cancels routed downloads). */
const blob = (name: string, delay: string, body: string = CSV) => `setTimeout(() => {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([${JSON.stringify(body)}], { type: "text/csv" }));
  a.download = ${JSON.stringify(name)}; document.body.append(a); a.click();
}, ${delay});`;

export function wealthsimple(l: Layout = {}): Files {
  const spend = l.spend ?? [["Chequing", "$300.00"], ["Credit card", "$40.00"], ["Own's savings", "$7.00"]];
  const groups = l.groups ?? [
    { label: "TFSA", accounts: [["Retirement fund", "$900.00"], ["TFSA", "$100.00"]] },
    { label: "FHSA", accounts: [["FHSA", "$2.00"]] },
    { label: "Non-registered", accounts: [["Non-registered", "$5.00"]] },
  ];
  const dialogAccounts = l.dialogAccounts ?? ["Chequing", "Credit card"];
  const nFiles = l.files ?? dialogAccounts.length;
  const csvs = EXPORTS(l.digits?.[0] ?? "5678");
  const exports = Array.from({ length: nFiles }, (_, i) => csvs[(l.exports ?? ["card", "chequing"])[i] ?? "other"]);
  const statements = l.statements ?? [
    { header: "November 2026", rows: ["Account one", "Account two"] },
    { header: "October 2026", rows: ["Account one", "Account two"] },
  ];
  // Seen live: the link itself holds no text; the name and amount are spans next to it.
  let n = 0;
  // Account pages (seen live): the account's own button holds its last digits, a heading its balance.
  const pages: Files = {};
  spend.slice(0, 2).forEach(([name, amount], i) => {
    const card = /card/i.test(name);
    pages[`${H}/app/account-details/id-${i}.html`] = html(
      `${nav}<h1><div role="button"><p>${name}</p></div></h1>
      ${card ? `<button type="button"><p>Manage card •• ${l.digits?.[i] ?? "9012"}</p></button><p>Total balance</p><h2>${amount}</h2><h2>Cash back</h2>`
        : `<button type="button" aria-label="View account details"><span>•••• ${l.digits?.[i] ?? "5678"}</span></button><h1>${amount}</h1>`}
      <button type="button">Add money</button><button type="button">Transfer money</button>`,
    );
  });
  const li = ([name, amount]: [string, string]) =>
    `<li style="position:relative;min-height:30px"><a href="/app/account-details/id-${n++}" style="position:absolute;inset:0"></a><span><span>${name}</span></span><span><div><span>${amount}</span></div></span></li>`;
  const home = html(
    `${nav}<button type="button">Add account</button>
    <div><h2>Spend and Save</h2><div><ul role="list">${spend.map(li).join("")}</ul></div></div>
    <div><div><h2>Investments</h2></div><div><ul role="list">${groups
      .map((g) =>
        g.label
          ? `<li><div><button type="button"><span><span>${g.label}</span><span>${g.accounts.length} accounts</span></span><span>$9.99</span></button>
            <div><ul role="list">${g.accounts.map(li).join("")}</ul></div></div></li>`
          : g.accounts.map(li).join(""),
      )
      .join("")}</ul></div></div>
    <h2>Suggested accounts</h2><button type="button">Open account</button>
    <button type="button">Add money</button><a href="/app/transfer">Interac e-Transfer</a>`,
  );
  return {
    // The start page already shows Home (the person's session is good).
    [`${H}/app/login.html`]: home,
    [`${H}/app/home.html`]: home,
    ...pages,
    // A money page that starts a download when it loads: if the run ever opens it, an extra file shows.
    [`${H}/app/transfer.html`]: html(`<h1>Transfer</h1>`, blob("money-page.csv", "50")),
    [`${H}/app/activity.html`]: html(
      `${nav}<h1>Activity</h1>
      <button type="button" onclick="document.getElementById('dl').hidden=false">Download activities</button>
      <div role="dialog" id="dl" aria-modal="true" hidden>
        <div id="s1"><h2>Download activities</h2>
          <input type="radio" id="f-csv" name="f" value="csv" checked><label for="f-csv">CSV</label>
          <input type="radio" id="f-pdf" name="f" value="pdf"><label for="f-pdf">PDF</label>
          <button type="button" onclick="s1.hidden=true;s2.hidden=false">Next</button></div>
        <div id="s2" hidden><button type="button" onclick="s2.hidden=true;s1.hidden=false">Back</button>
          <input type="checkbox" id="all" onchange="document.querySelectorAll('.acct').forEach(c => c.checked = this.checked)"><label for="all">All accounts</label>
          ${dialogAccounts.map((n, i) => `<input type="checkbox" class="acct" id="a${i}"><label for="a${i}">${n}</label>`).join("")}
          <button type="button" id="go">Download CSV</button></div>
      </div>
      <a href="/app/transfer">Send money</a>`,
      `document.getElementById("go").onclick = () => {
        if (!document.getElementById("all").checked) return;
        document.getElementById("dl").hidden = true;
        ${exports.map((body, i) => blob("exp.csv", String(i * 150), body)).join("\n        ")}
      };`,
    ),
    [`${H}/app/docs.html`]: html(
      `${nav}<h1>Documents</h1>
      <button type="button" onclick="st.hidden=true">All documents</button>
      <button type="button" onclick="st.hidden=false">Statements</button>
      <button type="button">Tax documents</button><button type="button">Other documents</button>
      <div id="st" hidden>${statements
        .map(
          (g) => `<section>${l.monthInRow ? "" : `<div>${g.header}</div>`}${g.rows
            .map(
              (r) => `<div class="row"><span>${r}${l.monthInRow ? ` ${g.header}` : ""}</span>
        <button type="button" onclick="location.href='/st.csv'">CSV</button><button type="button">PDF</button></div>`,
            )
            .join("")}</section>`,
        )
        .join("")}</div>`,
    ),
    [`${H}/st.csv`]: CSV,
  };
}
