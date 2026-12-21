import { CSV, field, html, reveal, type Files } from "../../helpers.ts";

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

/** Seen 2026-12-21: the Activity page has no Download button; the report form
 * is on its own page. */
export function paypalReportsPage(): Files {
  const h = "www.paypal.com";
  const files = paypal();
  files[`${h}/reports/dlog.html`] = String(files[`${h}/activity.html`]).replace('<div id="f" hidden>', '<div id="f">');
  files[`${h}/activity.html`] = html(`<h1>Activity</h1><input aria-label="Search">`);
  return files;
}
