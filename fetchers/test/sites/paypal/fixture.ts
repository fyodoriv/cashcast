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
