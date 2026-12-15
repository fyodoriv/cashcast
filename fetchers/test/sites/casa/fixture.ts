import { CSV, field, html, reveal, type Files } from "../../helpers.ts";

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
