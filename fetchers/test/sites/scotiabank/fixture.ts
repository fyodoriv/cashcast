import { accounts, field, html, PDF, qfx, reveal, type Files } from "../../helpers.ts";

const TRUSTED = `document.querySelectorAll("a[data-trusted]").forEach((a) => a.addEventListener("click", (e) => { if (!e.isTrusted) e.preventDefault(); }));`;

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
      <a data-trusted href="/my-accounts/chequing/a1.html?accountKey=S1">Open account Preferred Package</a>
      <a data-trusted href="/my-accounts/chequing/a2.html?accountKey=S2">Open account Momentum Savings</a>
      <a href="/si.html">Smart Investor RRSP</a>`,
      TRUSTED,
    ),
    [`${h}/my-accounts/chequing/a1.html`]: account(1),
    [`${h}/my-accounts/chequing/a2.html`]: account(2),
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

/** The accounts page seen 2026-12-21: no tables, no "Open account" links. Each
 * account is a link that shows its last four digits in brackets. The second one
 * has no download. */
export function scotiabankCards(): Files {
  const h = "www.scotiaonline.scotiabank.com";
  const files = scotiabank();
  const row = (n: number, name: string, four: string) =>
    `<li><div><a data-trusted href="/my-accounts/chequing/a${n}.html?accountKey=S${n}"><div><p>${name}</p><span>( ${four} )</span></div><p>$10.00</p></a></div></li>`;
  files[`${h}/index.html`] = html(
    `<h1>Accounts</h1><h2>Banking (3)</h2>
    <ul>${row(1, "CANARY-ACCOUNT", "3456")}${row(3, "No download here", "7777")}${row(2, "Momentum Savings", "1122")}</ul>`,
    TRUSTED,
  );
  // The account page outlined 2026-12-21: a named heading, a "Download" menu and a period select.
  // The transaction list arrives late, and again after the period changes. An
  // export asked for before it is there finds nothing.
  const account = (n: number) => html(
    `<h1>CANARY-ACCOUNT</h1>
    <select id="period"><option value="now">Current statement period</option><option value="all">All available transactions (up to 9 years)</option></select>
    <button type="button" aria-label="Download" onclick="${reveal("m")}"></button>
    <div id="m" hidden><button type="button">Download as PDF</button>
    <button type="button" id="q">Download as Quicken</button></div>
    <div role="dialog" id="none" hidden><h1>No transactions to download</h1></div>
    <table><tbody id="rows"></tbody></table>`,
    `let listed = "";
    const load = (period) => { listed = ""; document.getElementById("rows").innerHTML = "";
      setTimeout(() => { listed = period; document.getElementById("rows").innerHTML = "<tr><td>row</td></tr>"; }, 1500); };
    load("now");
    document.getElementById("period").onchange = (e) => load(e.target.value);
    document.getElementById("q").onclick = () => {
      if (listed === "all") location.href = "/export-${n}.qfx"; else document.getElementById("none").hidden = false;
    };`,
  );
  files[`${h}/my-accounts/chequing/a1.html`] = account(1);
  files[`${h}/my-accounts/chequing/a2.html`] = account(2);
  files[`${h}/my-accounts/chequing/a3.html`] = html(`<h1>No download here</h1>`);
  return files;
}

/** An account with nothing to download says so in a dialog (seen 2026-12-21). */
export function scotiabankEmptyAccount(): Files {
  const h = "www.scotiaonline.scotiabank.com";
  const files = scotiabankCards();
  files[`${h}/index.html`] = String(files[`${h}/index.html`])
    .replace(/<li><div><a[^>]*a3\.html.*?<\/li>/, "")
    .replace("<ul>", `${accounts("Banking", [["Momentum Savings 98765 00011 22", "$10.00"]])}${accounts("Credit cards", [["Scene+ Visa 4538 *** 6789", "-$20.00"]])}<ul>`);
  files[`${h}/my-accounts/chequing/a2.html`] = html(
    `<h1>USD Savings</h1><button type="button" aria-label="Download" onclick="${reveal("m")}"></button>
    <div id="m" hidden><button type="button" onclick="${reveal("none")}">Download as Quicken</button></div>
    <div role="dialog" id="none" hidden><h1>No transactions to download</h1></div>`,
  );
  return files;
}

/** An investment account (outlined 2026-12-21) has tabs and no export. Coming
 * back from it, the accounts page navigates once more while it loads. */
export function scotiabankInvestment(): Files {
  const h = "www.scotiaonline.scotiabank.com";
  const files = scotiabankEmptyAccount();
  files[`${h}/index.html`] = String(files[`${h}/index.html`])
    .replace("<h1>Accounts</h1>", `<script>if (sessionStorage.bounce) { sessionStorage.removeItem("bounce"); location.replace("/index.html?again"); }</script><h1>Accounts</h1>`)
    .replace("<ul>", `<ul><li><a href="/my-accounts/other/invest.html">Plan ( 5555 )</a></li>`);
  files[`${h}/my-accounts/other/invest.html`] = html(
    `<h1>Account information</h1><button role="tab" type="button">Overview</button>`,
    `sessionStorage.bounce = "1";`,
  );
  return files;
}
