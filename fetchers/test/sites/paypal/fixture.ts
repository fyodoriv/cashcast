import { CSV, html, type Files } from "../../helpers.ts";

/** The report page as outlined 2026-12-21: a date range box (default "Since last
 * download") with preset list items, a format select behind a custom button,
 * "Create Report", and a table of finished reports. "Refresh" stays on the page
 * after the new report is built. Tests run with today = 2026-12-06. */
export function paypal(presets = ["Since last download", "Past month", "Past 6 months"], same = false, sameRange = "Jun 6, 2026 - Dec 6, 2026", lostPick = false, first = ""): Files {
  const h = "www.paypal.com";
  const row = (file: string, date: string, range: string) =>
    `<tr><td>Balance affecting</td><td>${date}</td><td>${range}</td><td>CSV</td><td><button type="button" onclick="location.href='/${file}'">Download</button></td></tr>`;
  const six = "Jun 6, 2026 - Dec 6, 2026";
  const short = "Nov 30, 2026 - Dec 6, 2026";
  return {
    [`${h}/signin.html`]: html(`<h1>Summary</h1><a href="/activity.html">Activity</a>`),
    [`${h}/reports/dlog.html`]: html(
      `<input id="range" value="Since last download" readonly><label for="range">Date range</label>
      <ul id="presets" hidden>${presets.map((p) => `<li>${p}</li>`).join("")}</ul>
      <select style="display:none"><option>Format</option><option>CSV</option><option>PDF</option></select>
      <button type="button" id="mk">Create Report</button>
      <button type="button" id="again" hidden>Refresh</button>
      <table><thead><tr><th>Report type</th><th>Request date</th><th>Date range</th><th>Format</th><th>Action</th></tr></thead>
      <tbody id="rows">${first && row("old.csv", "Nov 1, 2026", first)}${same ? row("report.csv", "Dec 6, 2026", sameRange) : row("old.csv", "Nov 1, 2026", short)}</tbody></table>`,
      `const box = document.getElementById("range"), list = document.getElementById("presets");
      box.onclick = () => { list.hidden = false; };
      const deaf = ${lostPick} && !sessionStorage.getItem("seen"); sessionStorage.setItem("seen", "1");
      list.onclick = (e) => { if (deaf) return; box.value = e.target.textContent; list.hidden = true; };
      document.getElementById("mk").onclick = () => { document.getElementById("again").hidden = false; };
      let made = false;
      document.getElementById("again").onclick = () => {
        if (made || ${same}) return; made = true;
        const long = box.value === "Past 6 months";
        document.getElementById("rows").insertAdjacentHTML("afterbegin", long
          ? ${JSON.stringify(row("report.csv", "Dec 6, 2026", six))}
          : ${JSON.stringify(row("old.csv", "Dec 6, 2026", short))});
      };`,
    ),
    [`${h}/report.csv`]: CSV,
    [`${h}/old.csv`]: "OLD,REPORT\n",
  };
}
