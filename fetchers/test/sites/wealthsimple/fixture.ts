import { CSV, field, html, reveal, type Files } from "../../helpers.ts";

export function wealthsimple(): Files {
  const h = "my.wealthsimple.com";
  const item = (name: string, value: string) =>
    `<li><h3>${name}</h3><span data-testid="account-balance">${value}</span></li>`;
  return {
    [`${h}/app/login.html`]: html(
      `<h1>Home</h1><ul aria-label="Accounts">
        ${item("Chequing 5678", "$300.00")}${item("Credit card 9012", "$40.00")}
        ${item("TFSA", "$1,000.00")}${item("TFSA CANARY-NAME", "$1.00")}${item("Crypto", "$2.00")}${item("Non-registered", "$5.00")}
      </ul><a href="/app/activity">Activity</a><a href="/app/documents">Documents</a>`,
    ),
    [`${h}/app/activity.html`]: html(
      `<h1>Activity</h1><a href="/app/documents">Documents</a><button type="button" onclick="${reveal("ex")}">Export</button>
      <div role="dialog" aria-label="Export activity" id="ex" hidden>
        ${field("All accounts", `<input type="checkbox">`, "all")}
        ${field("Chequing account", `<input type="checkbox">`, "c1")}
        ${field("TFSA account", `<input type="checkbox">`, "c2")}
        <button type="button" id="go">Download CSV</button>
      </div>`,
      `document.getElementById("go").onclick = () => {
        if (!document.getElementById("all").checked) return;
        // One CSV per account, built in the page (a routed request with a
        // download attribute is cancelled by Playwright, so fixtures use blobs).
        ["exp-1.csv", "exp-2.csv"].forEach((f, i) => setTimeout(() => {
          const a = document.createElement("a");
          a.href = URL.createObjectURL(new Blob([${JSON.stringify(CSV)}], { type: "text/csv" }));
          a.download = f; document.body.append(a); a.click();
        }, i * 200));
      };`,
    ),
    [`${h}/app/documents.html`]: html(
      `<h1>Documents</h1><table><thead><tr><th>Document</th><th>Get</th></tr></thead><tbody>
        <tr><td>Monthly statement November 2026</td><td><button type="button" onclick="location.href='/st-1.csv'">Download CSV</button></td></tr>
        <tr><td>Tax slip</td><td><button type="button">Download PDF</button></td></tr>
      </tbody></table>`,
    ),
    [`${h}/st-1.csv`]: CSV,
  };
}
