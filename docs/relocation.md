# Compare a move

Open **Relocation** next to **Tax**. Choose your current city, then check the
gross annual salary and monthly costs in CAD. Toronto is the initial baseline.
Cashcast keeps the gross salary fixed. Select the locations your employer allows.
Excluded places stay visible for comparison. Permission to work abroad, visas
and payroll arrangements still need separate confirmation.

1. Check the defaults. Salary comes from `income.employment`. Current rent uses
   `rent.monthly` or the monthly average of categories containing the word
   “rent”. Spending uses `goals.monthly_spending` or up to 12 complete months
   of Cashcast history. It subtracts rent once. If your categories omit rent,
   include a mortgage or use a different label, enter the non-rent total yourself.
2. Select **Canadian cities** or **Canada, United Kingdom and Australia**, then
   **Compare places**. The first row always uses your actual budget. Elsewhere
   the model scales your non-rent spending by the destination basket divided
   by your city's basket. It adds local one-bedroom rent. Monthly savings equal
   take-home less those two costs. Change is the difference from your first row.
   A dash marks missing information.
3. Name the scenario and choose **Save scenario**. The same name updates it.
   Use a new name for another version. Open a saved scenario to recalculate
   with current prices. Inputs and cached prices stay in that person's local
   Cashcast folder. They survive server restarts.

## Prices and coverage

**Sync prices** requests all six cities and all three countries regardless of
the selected baseline. Loading, comparing and saving work offline. Each provider
updates as one set. A missing or malformed response keeps its last usable set.
The source panel shows dates and differences. The comparison uses one provider
at a time. National data can hide large city differences.

- [Statistics Canada asking rents](https://www150.statcan.gc.ca/t1/tbl1/en/tv.action?pid=4610009201)
  and [market baskets](https://www150.statcan.gc.ca/t1/tbl1/en/tv.action?pid=1110006601)
  cover Toronto, Montréal, Ottawa (Ontario side), Vancouver, Victoria and Calgary.
  The reference-family threshold less shelter supplies a relative cost factor.
  Victoria uses the B.C. group of 100,000–499,999 residents.
- [Livingcost](https://livingcost.org/cost/canada) supplies crowdsourced
  one-person expenses and a central 40 m² one-bedroom. The Bank of Canada's
  [USD/CAD rate](https://www.bankofcanada.ca/valet/observations/FXUSDCAD/json?recent=1)
  converts USD prices. This is the default for countries.
- [Numbeo](https://www.numbeo.com/api/doc.jsp) is optional. An owner can set
  `NUMBEO_API_KEY` in the server environment or their private Cashcast
  `.env`. Sync uses nine API calls on a complete run. It requests CAD prices
  and compares a central one-bedroom with a proxy for everyday costs. The proxy
  uses four weekly purchases of one litre of milk, a loaf of bread, a dozen
  eggs and a kilogram of rice, plus monthly broadband. This self-reported
  basket has narrower coverage than the public estimates.
- [Nomads](https://nomads.com/faq/is-there-a-nomadscom-api-9440039) offers no
  public API. Cashcast does not use membership credentials or scrape accounts.

## Tax assumptions

Use these estimates for planning. Canada uses 2026 year-end residence tax,
Ontario employment and annual deductions averaged over twelve months.
The Canada row keeps the baseline province for tax. The UK row uses England.
Australia and England assume full-year local payroll at the same CAD salary
and 2026–27 tax rates. The comparison excludes cross-border withholding,
treaties and move-year adjustments. Enter annual CAD tax and payroll overrides
for either foreign destination if you have more specific estimates.
Each row links its sources and describes the assumptions.
