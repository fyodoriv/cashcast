import { field, html, PDF, XLSX, zip, type Files } from "../../helpers.ts";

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
