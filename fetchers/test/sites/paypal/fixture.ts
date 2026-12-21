import { CSV, html, type Files } from "../../helpers.ts";

/** The report page as outlined 2026-12-21: a format select behind a custom
 * button, "Create Report", and a table with one "Download" per finished report.
 * "Refresh" stays on the
 * page after the new report is built (seen 2026-12-21). */
export function paypal(): Files {
  const h = "www.paypal.com";
  const row = (file: string, date: string) =>
    `<tr><td>Balance affecting</td><td>${date}</td><td>CSV</td><td><button type="button" onclick="location.href='/${file}'">Download</button></td></tr>`;
  return {
    [`${h}/signin.html`]: html(`<h1>Summary</h1><a href="/activity.html">Activity</a>`),
    [`${h}/reports/dlog.html`]: html(
      `<select style="display:none"><option>Format</option><option>CSV</option><option>PDF</option></select>
      <button type="button" id="mk">Create Report</button>
      <button type="button" id="again" hidden>Refresh</button>
      <table><thead><tr><th>Report type</th><th>Request date</th><th>Format</th><th>Action</th></tr></thead>
      <tbody id="rows">${row("old.csv", "Nov 1, 2026")}</tbody></table>`,
      `document.getElementById("mk").onclick = () => { document.getElementById("again").hidden = false; };
      document.getElementById("again").onclick = () => {
        document.getElementById("rows").insertAdjacentHTML("afterbegin", ${JSON.stringify(row("report.csv", "Dec 21, 2026"))});
      };`,
    ),
    [`${h}/report.csv`]: CSV,
    [`${h}/old.csv`]: "OLD,REPORT\n",
  };
}
