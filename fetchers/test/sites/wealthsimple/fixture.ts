// Synthetic copy of the Wealthsimple layout seen live on 2026-12-22 (structure and
// control names only; every name, amount and account here is invented).
import { CSV, html, type Files } from "../../helpers.ts";

const H = "my.wealthsimple.com";

export interface Layout {
  /** Home links: label and amount. The first two sit under Spend and Save. */
  accounts?: [string, string][];
  /** Activity dialog: account checkboxes, and how many files the download gives. */
  dialogAccounts?: string[];
  files?: number;
  /** Statement groups, newest first: a header text and one account row each. */
  statements?: { header: string; rows: string[] }[];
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

/** Script text that downloads one CSV after `delay` ms (a blob: Playwright cancels routed downloads). */
const blob = (name: string, delay: string) => `setTimeout(() => {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([${JSON.stringify(CSV)}], { type: "text/csv" }));
  a.download = ${JSON.stringify(name)}; document.body.append(a); a.click();
}, ${delay});`;

export function wealthsimple(l: Layout = {}): Files {
  const accounts = l.accounts ?? [
    ["Chequing", "$300.00"],
    ["Credit card", "$40.00"],
    ["TFSA", "$1,000.00"],
    ["FHSA", "$2.00"],
    ["Non-registered", "$5.00"],
  ];
  const dialogAccounts = l.dialogAccounts ?? ["Chequing", "Credit card", "TFSA"];
  const nFiles = l.files ?? dialogAccounts.length;
  const statements = l.statements ?? [
    { header: "November 2026", rows: ["Account one", "Account two"] },
    { header: "October 2026", rows: ["Account one", "Account two"] },
  ];
  const link = ([n, v]: [string, string], i: number) =>
    `<a href="/app/account-details/id-${i}"><span>${n}</span><span>${v}</span></a>`;
  const home = html(
    `${nav}<button type="button">Add account</button>
    <h2>Spend and Save</h2>${accounts.slice(0, 2).map((a, i) => link(a, i)).join("")}
    <h2>Investments</h2>${accounts.slice(2).map((a, i) => link(a, i + 2)).join("")}
    <h2>Suggested accounts</h2><button type="button">Open account</button>
    <button type="button">Add money</button><a href="/app/transfer">Interac e-Transfer</a>`,
  );
  return {
    // The start page signs in by itself, then lands on Home.
    [`${H}/app/login.html`]: html(`<h1>Welcome</h1>`, `setTimeout(() => location.replace("/app/home"), 100)`),
    [`${H}/app/home.html`]: home,
    // A money page that starts a download when it loads: if the run ever opens it, an extra file shows.
    [`${H}/app/transfer.html`]: html(`<h1>Transfer</h1>`, blob("money-page.csv", "50")),
    [`${H}/app/activity.html`]: html(
      `${nav}<h1>Activity</h1>
      <button type="button" onclick="document.getElementById('dl').hidden=false">Download activities</button>
      <div role="dialog" id="dl" aria-modal="true" hidden>
        <div id="s1"><h2>Download activities</h2>
          <label><input type="radio" name="f" value="csv" checked>CSV</label>
          <label><input type="radio" name="f" value="pdf">PDF</label>
          <button type="button" onclick="s1.hidden=true;s2.hidden=false">Next</button></div>
        <div id="s2" hidden><button type="button" onclick="s2.hidden=true;s1.hidden=false">Back</button>
          <label><input type="checkbox" id="all" onchange="document.querySelectorAll('.acct').forEach(c => c.checked = this.checked)">All accounts</label>
          ${dialogAccounts.map((n, i) => `<label>${n}<input type="checkbox" class="acct" id="a${i}"></label>`).join("")}
          <button type="button" id="go">Download CSV</button></div>
      </div>
      <a href="/app/transfer">Send money</a>`,
      `document.getElementById("go").onclick = () => {
        if (!document.getElementById("all").checked) return;
        document.getElementById("dl").hidden = true;
        for (let i = 0; i < ${nFiles}; i++) { ${blob("exp.csv", "i * 150")} }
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
