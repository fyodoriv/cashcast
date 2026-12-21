import { html, PDF, type Files } from "../../helpers.ts";

export function sunlife(): Files {
  const h = "www.sunnet.sunlife.com";
  const row = (d: string, fund: string) =>
    `<tr><td>${d}</td><td>Group RRSP</td><td><strong>Contribution</strong><div>${fund}</div><div>1.5 units at $10.00</div></td><td>$15.00</td></tr>`;
  return {
    [`${h}/signin/mysunlife/home.wca.html`]: html(
      `<h1>My Financial Centre</h1><p data-testid="plan-total">$12,345.67</p><a href="/manage.html">Manage plan</a>`,
    ),
    [`${h}/manage.html`]: html(`<a href="/history.html">View transaction history</a>`),
    [`${h}/history.html`]: html(`<a href="/details.html">Details</a><a href="/statements.html">Statements</a>`),
    [`${h}/details.html`]: html(
      `<table class="transHistActivityDetail"><tr><th>Date</th><th>Plan</th><th>Description</th><th>Amount</th></tr>
      ${row("02 Nov 2026", "CANARY-PAYEE Balanced Fund")}${row("01 Oct 2026", "Index Fund")}</table>
      <a href="/statements.html">Statements</a>`,
    ),
    [`${h}/statements.html`]: html(`<h1>Statements</h1><a href="/st-nov.pdf">Statement for November 2026</a>`),
    [`${h}/st-nov.pdf`]: PDF,
  };
}
