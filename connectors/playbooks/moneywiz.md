# MoneyWiz playbook

MoneyWiz is a desktop and phone app, not a website. cashcast connects to it on this Mac:

- **Read:** `bin/cashcast import` and `bin/cashcast moneywiz status` read a copy of the MoneyWiz database. Reading never writes the original file.
- **Write:** `bin/cashcast moneywiz sync` adds rows through MoneyWiz's own `moneywiz://` links. MoneyWiz saves them and syncs them like rows you type.
- **Edit:** `bin/cashcast moneywiz edit` changes existing rows and categories through MoneyWiz's own Core Data model (see `edit-in-place`).
- **Categories:** `bin/cashcast moneywiz categories` keeps your category tree tidy through numbered migrations you can roll back (see `manage-categories`).

Cashcast removes the temporary read copy when a read finishes or a copy fails.
If a process is killed, the next database open removes the copy once that
process ID is no longer in use. Cleanup skips symbolic links.

## The flow

1. You record only cash (and anything no bank sees) in MoneyWiz.
2. Bank and card exports land in `private/users/<you>/inbox/`. Download them, or let `api download` fetch them.
3. You run `bin/cashcast moneywiz sync`.
4. It matches every bank and card row with the MoneyWiz account that follows that export.
5. MoneyWiz gets the rows it is missing. A card payment seen from both sides becomes one transfer.
   When one side is already a plain expense or income in MoneyWiz (it came in an earlier run), the other side waits: `edit --fixes` deletes the plain row, and the next sync adds both sides as one transfer, so each balance ends where it was. A pair qualifies when the bank amounts are opposite, at most 3 days apart, in two linked accounts of one currency, and one side reads like a transfer ("TRANSFER", "E-TRANSFER", "WITHDRAWAL", or a card payment) or the bank's Transfer mark names the other account. The delete loses each row's category, memo, tags and split, so a pair with a split row is left alone; `edit --fixes` also skips a pair the next sync would not add back as one transfer. `edit --fixes --dry-run` prints one line per marked pair with no repair, with the count of rows stopped at each gate. The applying sync with `fixes = "edit"` runs the sync once more after such an edit (tests `a_transfer_side_already_in_moneywiz_becomes_one_transfer`, `two_plain_sides_of_a_transfer_become_one_transfer`).
6. A row whose amount differs from the bank gets a correction row for the difference (memo `cashcast fix #…`). If the balance still differs, for example because of a wrong opening balance, one balance correction makes it match.
7. Rows that are in MoneyWiz but not at the bank go to `out/moneywiz-fixes.md` for you: a duplicate, or a charge not posted yet. With such rows open, the balance is not corrected.

## Before you start

- MoneyWiz runs on this Mac, and you are signed in.
- Each MoneyWiz account that follows a bank export has the same name as the export's account, or a line under `[moneywiz.accounts]` in `cashcast.toml` (`moneywiz coverage` suggests these lines). A cash account follows an export only through such a line:

  ```toml
  [moneywiz]
  # db = "~/Library/Containers/.../MoneyWiz_iCloud.sqlite"   # default: found on this Mac
  since = "2026-01-01"      # never touch older rows
  # match_days = 4          # a row matches a bank row up to 4 days away
  # match = "loose"         # rows typed by hand: pair by direction, amount within 25 % and date; the bank wins. Default "strict"
  # fixes = "list"          # only list wrong amounts; default "adjust" corrects them; "edit" edits them in place
  # import = true           # the forecast reads your cash accounts from MoneyWiz
  # writer = "core-data"    # lets `moneywiz edit` change rows and categories in place
  # writer_checksum = "…"   # the MoneyWiz model you allowed for live edits (the first `moneywiz edit` prints it)

  [moneywiz.accounts]
  "Scotia Chequing" = "Scotiabank Chequing"   # MoneyWiz name = export account name
  "Group RRSP" = "Sun Life RRSP"              # an investment account follows its ledger's cash rows

  [moneywiz.connectors]
  "Work card" = "wealthsimple"                # an account whose name does not say its bank

  [moneywiz.out_of_scope]
  "Old bank" = "closed in 2023, no exports"   # coverage shows this reason instead of a gap

  [moneywiz.accepted]
  "Chequing" = "2023-10-30: no statement that old"  # rows to this day: MoneyWiz is the record

  [moneywiz.accepted_net_zero]
  "Savings" = "2024-03-01,2024-05-02: test pairs"  # rows with no bank row, accepted while they sum to 0.00
  ```

- You grant the write once, in Terminal: `bin/cashcast consent grant local:moneywiz`.
- If you turned off MoneyWiz bank sync for the accounts cashcast feeds, rows will not arrive twice.

## Actions

### check-coverage

1. Run `bin/cashcast moneywiz coverage`. It reads a copy of MoneyWiz and the inbox and prints counts only.
2. The first lines give the share of your MoneyWiz rows (all accounts but cash) that the exports in the inbox match, all time and for the last 12 months.
   With `[moneywiz] since` set, the next lines hold the goal from that day on: every MoneyWiz row matched and 0 bank rows missing ("Coverage since …"). "History gaps since …" names each account still open and what closes it: the days to download ("download 2020-01-01 to 2020-06-30"), bank rows to add (`moneywiz sync`), or MoneyWiz rows no bank row matches (`moneywiz edit --fixes`). Accounts in `[moneywiz.out_of_scope]` are left out of the goal and listed as "Left out on purpose". The Sunday run lists the gaps under "Not up to date" until none are left (test `coverage_since_names_every_gap_from_the_start_day`). "Open MoneyWiz rows since …" lists each row still open (account, day, amount, kind, the other account of a transfer; never the payee), up to 30, so the owner can decide each one. A 0.00 deposit, withdrawal, refund or transfer changes no balance and no bank file lists it: it counts as covered (owner, 2026-11-16).
3. The table names one gap per account, most missing rows first: an export to download, a link to add under `[moneywiz.accounts]`, or a reader or connector that is missing.
4. "Suggested links" lists exports of the same bank and kind that no MoneyWiz account follows yet. Check each, then add the lines to `cashcast.toml`.
5. "Match rate per export" shows how the bank rows pair up. Rows to add are split by why they found no partner: sign flipped, the same amount further away in time, an amount within 1.00, or nothing alike.
6. Investment accounts follow the cash rows of their ledger: a Sun Life transactions file makes one account per plan ("Sun Life RRSP", "Sun Life TFSA"), an E*TRADE transactions file makes "E*TRADE" (USD). A Wealthsimple activity file makes "Wealthsimple Cash" and "Wealthsimple Credit" from its spending accounts, and one account per investment account, named by its type and the last six characters of its id ("Wealthsimple TFSA …123CAD"). Contributions, withdrawals, dividends, interest, fees, buys and sells become rows; fund switches do not. The cash import never reads these rows. An investment account in `[moneywiz.investments]` links to its broker's cash rows on its own: the one export account whose ids the mapping takes (all of them; with a CAD and a USD side, the one in the account's currency; with a second account of the type that has cash only, the one with the trades, test `an_investment_link_picks_the_account_with_the_trades`). Trades in such an account count as covered when a broker trade pairs with them (the pairing `diagnose` uses), so its coverage shows cash rows and trades together.
7. An account with no export of its own (a stock plan that only wires money out) still counts a transfer row as covered when the other side of that MoneyWiz transfer matches a bank row: the same two accounts, within 4 days, within 2 % of the amount in one currency (a wire fee, or a bank amount `edit --fixes` wrote on that side only). Its Source reads "transfers a bank row matches" (test `transfers_into_a_matched_account_cover_an_account_with_no_export`).
8. An account named for no bank: add its connector under `[moneywiz.connectors]`. An account no export will cover: add the reason under `[moneywiz.out_of_scope]`. Rows older than any file the bank still gives: once the owner decides MoneyWiz is the record there, add `"<account>" = "<last day>: <reason>"` under `[moneywiz.accepted]`. Coverage counts those rows and its Source adds "owner accepted MoneyWiz to <day>" (test `accepted_rows_count_as_covered_up_to_their_day`). Small MoneyWiz-only rows that cancel out (a 1.00 test deposit and its withdrawal): add `"<account>" = "<day>,<day>: <reason>"` under `[moneywiz.accepted_net_zero]`. Coverage counts the open rows of those days while they sum to 0.00; when they stop, it reopens them and prints a warning with the new sum (test `net_zero_rows_are_accepted_until_they_stop_cancelling_out`). When the gap reads "download newer rows" but you already downloaded them, read its brackets: "the loader set aside N newer bank rows: <rule>" names the rule that dropped them (alias rows on days the account's own files hold, PDF rows on days a CSV or QFX holds, a $1 card check); "no bank file in the inbox holds a newer row" means download again (test `a_newer_gap_names_the_bank_rows_the_loader_set_aside`). A bank account you keep out of MoneyWiz (an unused savings account): add `"<export account>" = "<reason>"` under `[moneywiz.not_tracked]`, and the sync stops listing it under "Export accounts with no MoneyWiz account" (test `a_cash_account_follows_an_export_only_when_named_in_the_config`). A savings account that holds money for someone else (a gift): add `"<export account>" = "People/Gifts"` under `[moneywiz.gift_accounts]` (an empty value means People/Gifts). It is not tracked, so the sync lists and sends none of its rows. Money moved into it from a tracked account is sent as a plain expense in that category on its bank day (not a transfer), money back as an income in it, and `edit --fixes` sets the category on the row MoneyWiz already holds (tests `money_into_a_gift_account_is_a_gifts_expense_and_money_back_an_income`, `a_row_already_in_moneywiz_for_a_gift_move_gets_the_gifts_category`). A category of the other type than the row (an expense category on money back) is left off, as for any link (`link_category`). Moves match by opposite amount within 3 days. Moves between your own accounts (`find_moves`): the same amount pairs within 3 days (7 from 1,000.00) when one side reads like a transfer or its bank file marks it as a move to another own account (the Transfer column), and `edit --fixes` plus the next sync make one transfer of it. A fee (receiving side short by at most 1 % and 50.00), two currencies (within 3 % at the day's rate) and a MoneyWiz-only side are only reported under "Own moves still plain" in the sync report, to convert by hand: deleting and re-adding them would drop the fee or the side. A row with two possible partners pairs with none and is listed as not paired, with the months to look at; nothing a text shares (a reference, a date, an account number) chooses between two candidates (test `two_possible_partners_are_never_chosen_by_a_shared_token`). The sync and every report leave out a pair `edit --fixes` would skip, a pair with a side in a held account included, so a bank row waits only for a repair that really comes (tests `a_bank_row_is_not_withheld_for_a_pair_the_edit_would_skip`, `a_bank_row_is_not_withheld_for_a_pair_whose_plain_row_sits_in_a_held_account`) (tests `a_large_move_pairs_up_to_seven_days_apart_and_a_small_one_only_three`, `sides_that_differ_by_a_small_fee_are_a_reported_move_never_a_dropped_fee`, `two_currencies_pair_at_the_days_rate_else_they_are_candidates`, `a_moneywiz_only_side_pairs_with_a_bank_side_when_the_text_reads_like_a_transfer`, `a_row_with_two_possible_partners_pairs_none_and_lists_both`).
9. Verify: after you add exports or links, the coverage share goes up.

#### Verify a card payment across a missing statement

An explained statement gap excludes some withdrawals from the sync match.
Cashcast can still check a one-sided payment from TD chequing to a TD card.
It needs a dated payment reference and a separate card receipt. Each bank
entry must uniquely match its own MoneyWiz row on day, amount and currency.
When an OFX download replaces overlapping PDF rows, the typed account and
the issuer statement for that account and day must agree.

A different link to either entry, a duplicate claim or a conflicting record
keeps the payment open. This check never changes the normal sync matches.
Run the edit preview and verify the complete proposed change on a copy.
After an approved repair, check the next preview for zero repeated joins.
Recheck every remaining transfer group and compare the coverage totals.

#### Verify transfers to a previous savings account

Use this only when the same MoneyWiz savings account represents an earlier
savings account and a later one. Verify the earlier bank’s deposit history and
the checking withdrawals first. In the private `cashcast.toml`, add a rule
with the two MoneyWiz names and the exact unlinked savings export label.
This example uses synthetic accounts and dates.

```toml
[[moneywiz.prior_savings]]
account = "Reserve"
from_account = "Chequing"
prior_export = "Savings …7777"
start = "2026-01-01"
end = "2026-03-31"
```

Both dates are inclusive. End before the first row of the current savings
export. Run `bin/cashcast moneywiz coverage` and check the savings row.
Cashcast checks each linked transfer separately. It needs a savings OFX or
QFX deposit with a stated currency and an independently matched withdrawal
from the checking account. Both bank entries must post on the same day,
within two days of their MoneyWiz entries, with the same currency and exact
opposite amounts. The checking side needs a typed OFX debit or transfer with
a stated currency, or a Scotiabank checking CSV linked to that currency.
The savings statement must identify the transfer in its OFX name field
as a customer transfer credit or PC FROM. A memo may add context. Evidence
of a reversal, fee or payment to another person blocks the match. Any stated
origin must agree with the checking account.
Bare reference numbers provide no proof. Repeated or unclear matches stay open.

When sync skips a gap explained by the surrounding checking statements,
the exact MoneyWiz withdrawal must stand in for that gap. Its bank debit
must fall in the same span. Cashcast still needs both bank entries and
both linked MoneyWiz rows. Any competing claim blocks the match. The report
counts sender and receiver label problems separately. One transfer may have
both problems. No raw label or account digits appear in these reasons.

The rule changes coverage only. It does not import rows, move money, change
balances, merge accounts or trust all entries up to a date. Removing the
rule or either bank record removes that proof on the next check.

#### Separate a wrong link between two real moves

MoneyWiz can link a withdrawal to a deposit of a different amount. Both rows
are real, but each one belongs to another move. The withdrawal's true deposit
then stays plain and counts as income.

`bin/cashcast moneywiz edit --fixes` moves the link when all of this holds:

- the withdrawal and the linked deposit have different amounts
- one plain deposit, and only one, equals the withdrawal near that day
- the bank files hold exactly one row for each of the three amounts near that day
- the bank files hold one source row for the deposit that stays, and a `[[moneywiz.prior_savings]]` rule declares its account as a former savings account of that deposit's account
- no account is a gift, untracked, pension or not counted account

The withdrawal is linked to its true deposit. The other deposit keeps its
amount, date and details, and only loses the link. No balance changes. The
rows stay out of every other fix of the same run. A doubt holds the link, and
the preview gives the count and the reason.

The deposit that stays keeps its old sender name as text. MoneyWiz has no
account for a savings account that is closed.

For the statistics check, a prior savings rule needs the same `from_account`,
and the former account must be `excluded` under `[accounts]`. Each bank
withdrawal explains one deposit only: an equal deposit in any other account
keeps the check open. A copy in a saved file of the same bank account does
not, unless one file holds two or the copies have different days. The rule's `end` does not
limit this check: a closed account can pay out after the current export starts.

### sync-from-exports

In the web app, the **Bank sync** view does every step below on one page: collect exports from Downloads, preview each account's rows, then choose **Send to MoneyWiz** once. This sends the reviewed links only. Collect new files before reviewing. If the batch changed, refresh it. The full weekly sync still handles automatic repairs. The steps below are the CLI way.

1. Preview the sync: `bin/cashcast moneywiz sync --dry-run`. It shows counts and sums per account and sends nothing.
2. Run it: `bin/cashcast moneywiz sync`. It first moves exports saved to Downloads in the last hour into the inbox, unopened ("Collected N export file(s)"; `--no-download` skips this). Then it opens MoneyWiz if it is closed and hands it the missing rows.
3. The report ends with "MoneyWiz saved N of N". Fewer saved means MoneyWiz is still busy: leave it open a minute, then run the dry run again.
4. Verify: in the dry run, every account shows "0 to add" and "matches the bank".
   The report also says how many synced rows have no category ("Categories to fix: N …", with cashcast's guesses). The rows are in `out/moneywiz-fixes.md` under "No category yet"; set their categories in MoneyWiz.
5. Running the command twice adds nothing twice. cashcast keeps a private list of every link it sent (`data/moneywiz-sent.json`: keyed hashes and dates, no rows; mode 600):
   - sent today: not sent again while MoneyWiz may still be saving it;
   - sent earlier, never seen in MoneyWiz: sent again;
   - seen in MoneyWiz, then gone (you deleted it there): listed in `out/moneywiz-fixes.md` and **not** sent again. To add those back, run `bin/cashcast moneywiz sync --resend`.
6. A bank row that matches two MoneyWiz rows equally well is a conflict. Nothing is added or corrected for it; pick the right row in `out/moneywiz-fixes.md`.
7. MoneyWiz CSV exports in the inbox are never treated as bank exports: they hold MoneyWiz's own rows.
8. **The ledger.** Each sync (a dry run too) saves every bank row's status in `data/moneywiz-ledger.json`: matched, fix, add, sent, conflict or held, with the days it was first seen, last checked and last changed (keyed hashes, no row text; mode 600). It also keeps the last 100 runs. The Bank sync view shows both.
8b. **Only the app's own database sends.** A sync that hands links to the real MoneyWiz app (no `CASHCAST_MONEYWIZ_OPEN`) refuses unless the file it read is the app's own database: links from a test's scratch copy would land in the owner's MoneyWiz (test `only_the_apps_own_database_may_send_to_the_real_app`; 2026-11-16).
9. **Cache.** A dry run with the same exports, MoneyWiz file and settings reuses the last report ("Cached: …") in about 0.1 s.
10. **Gate.** An account whose plan looks wrong is held, and nothing is sent for it. The report names the reason:
    - the sync would move MoneyWiz further from the bank's balance, by more than 100 or 5 % of that balance. Not held: the new rows replace an opening balance that stood in for them, so the opening-balance fix (adjust mode, or `edit --fixes` with `[moneywiz.balances]`) brings it to about 0 and MoneyWiz back to the bank (test `rows_that_replace_a_stand_in_opening_balance_are_not_held`);
      Also not held: a MoneyWiz row before the period stood in for the bank rows (a transfer in typed early, dividends never typed). The bank's own start balance, its balance less every row of the period, is not below 0 (outside a card), no MoneyWiz row of the period is left without a bank row, and MoneyWiz leads that start by what the sync adds. The balance correction the day before the period squares it (test `an_early_row_standing_in_for_bank_rows_is_not_held`);
    - a statement is missing: one PDF statement's closing balance is not the next one's opening. The report names the days to download (test `statements_that_do_not_chain_name_the_missing_month`); `coverage` lists them too. Days between two statements whose balance carries over (a weekend) are no break; nor is a month the bank never issued when MoneyWiz accounts for it: from the day before the statement ahead of the gap to the end of the one after it, MoneyWiz moves as the statements do (within max(100.00, 5 % of the closing)). The sync then leaves every row of those days alone on both sides, since a bank row near the gap would pair with a row typed for the missing month (tests `a_missing_month_moneywiz_accounts_for_holds_nothing`, `rows_around_a_month_moneywiz_stands_in_for_are_left_alone`; owner, 2026-11-16). What MoneyWiz moves across those days beyond the statements becomes one correction on the last missing day (memo "cashcast statement gap fix"), so MoneyWiz matches each statement's balance; "Balance over time" leaves those days out and counts the statements' change across them (test `a_stood_in_month_gets_one_correction_to_the_statements`). An account with statements and no bank row at all (a Scotia Smart Investor plan) gets the same kind of correction on each statement day MoneyWiz is off, and "Balance over time" compares those days; the chain's "Closings off the rows" skips it (test `a_statement_only_plan_gets_corrections_to_each_statement_day`);
      Also not held: an account in `[moneywiz.trust_bank]` ("MoneyWiz name" = "why"). The owner chose the bank there although rows typed in another form stand in for bank rows: the sync sends the bank's rows, one balance correction the day before the period squares the end, and `edit --fixes` cleans up (test `an_account_the_owner_trusts_the_bank_for_is_not_held`; owner, 2026-11-16).
      Also not held: an investment account whose new cash went into a buy that `edit --fixes` adds. The gate and the balance correction count the cash of each broker trade MoneyWiz lacks when the export holds its cash leg (a Wealthsimple "trade buy" row), so MoneyWiz reaches the bank after both steps. A Sun Life plan has no legs, so its balance stays as it is (test `a_deposit_spent_on_a_buy_the_edit_adds_is_not_held`; 2026-11-22).
    - there is no bank balance, and the sync would move MoneyWiz by more than 5,000. A balance read before the last bank row (an older file, or `[moneywiz.balances]`, while a newer download with no balance column, such as Wealthsimple's all-accounts export, adds later rows) carries forward by those rows to the last row's day, so the check still runs (test `a_balance_carries_forward_over_later_rows_of_a_file_without_one`);
    - more than a quarter of its bank rows would get a fix over 5 % (the pairs look like guesses).
    A transfer with one side in a held account waits with it, and so does the other account's balance correction; the report names those accounts ("Rows of other accounts in a transfer with a held account wait too"). A 0.00 bank row moves no money and MoneyWiz does not save one, so it is never added (test `a_zero_bank_row_is_never_added`). The balance corrections line names each account and amount. A bank balance dated before the last row still gets one: it compares on its own day, with the changes dated up to it (test `an_older_bank_balance_still_corrects_a_wrong_start`). When several files give one account's balance (a statement per period, or downloads on different days), the newest day wins; a balance with no day is current and beats any dated one (test `etrade_statement_closing_cash_is_the_balance_when_the_rows_lead_to_it`). A balance dated after the last row with a gap the rows do not explain means rows are missing after that row: download them before you sync, or the balance correction lands before the period.
11. **Reconcile rows.** A MoneyWiz reconcile row inside a synced period stood in for rows the bank lists. When the sync adds those rows, it offsets the reconcile row with a correction (memo `cashcast fix #<row>`). Nothing is deleted.
    MoneyWiz records **Adjust Balance** as a `ReconcileTransaction`. The database import keeps its effect on the account balance. Cashcast excludes the adjustment and its offset from spending, income, transfer matches and category review. A purchase called “New balance” or marked reconciled still counts. A description alone cannot identify an adjustment in a CSV.
12. **Check again.** `bin/cashcast moneywiz resync [--account NAME] [--from YYYY-MM-DD] [--to YYYY-MM-DD]` asks the next sync to check that range again, and to send again rows you deleted in MoneyWiz there. The web app has a "Check this account again" button per account.
13. **One row for several purchases.** With `match = "loose"`, a MoneyWiz row left over after the other passes pairs with 2 to 6 free bank rows of the same direction within a week, when their sum is within $1 and 0.5 % of it. None of them is added again.
14. **Rows with no bank row (loose).** A MoneyWiz row in the synced period that no bank row pairs with is offset (memo `cashcast fix #<row>`; nothing is deleted) when that brings MoneyWiz closer to the bank balance, or, with no balance, when the sync then moves MoneyWiz less. Ties of the same amount pair in date order. Strict mode only lists both.
15. **Batches.** The sync sends 50 links at a time (`CASHCAST_MONEYWIZ_BATCH`) and checks the database after each batch. When a batch shows none saved yet and more wait, the run stops: MoneyWiz may show a dialog (a negative-balance alert, for example) that makes it drop links, or it may only be slow in the background (it can keep rows in memory for minutes). The batch stays recorded as sent, so a rerun never sends it twice. Close any dialog, keep MoneyWiz in front, check with `--dry-run`, and use `--resend` only for rows still missing.
16. **Why a plan looks wrong.** `bin/cashcast moneywiz diagnose` prints counts only: how the fixes differ (cents, dollars, percent), duplicate rows across export files, reconcile and investment rows the matcher skips, where the rows to add may already be in MoneyWiz, and bank rows with a sign-flipped twin. Its "Balance over time" table compares MoneyWiz with the bank at the end of every bank day: days within $1, the worst day and its gap, and the lowest balance (a debit account below zero is flagged). A fund buy the export leaves out (an RRSP lists the contribution, not the buy it pays for the same day) counts on the bank side too; a buy the export lists itself (Wealthsimple) counts once (test `balance_history_counts_a_fund_buy_the_export_also_lists_once`). "Corrections `--fixes` keeps, and why" counts the `cashcast fix #` rows a fix run leaves, per reason: the account has no bank balance, the fixed row is gone, is in another account, is an investment row, or the account is a stock plan (transfers, split and foreign rows fold since 2026-11-08; test `diagnose_says_why_fixes_keeps_a_correction`). "Gap by month" gives MoneyWiz minus the bank at each month end: a flat gap from the first month is a wrong start (a balance correction fixes it); a step names the month that differs. "Statement chain" checks the PDF statements: each closing against the next opening, and the bank rows against each closing. "Statements against MoneyWiz units" sets each Sun Life statement's units per fund beside MoneyWiz's units that day (buy and sell rows plus opening shares; a fund pairs a symbol by name or most shared words) and MoneyWiz's cash; when all agree, `coverage` counts the account's rows up to that day (test `statement_units_check_moneywiz_and_cover_the_rows_before_them`). A statement older than the broker's history turns into buys on its day (see the `sunlife` playbook, `download-statements` step 5). "Broker rows to add, by activity type" sums a broker ledger's rows to add by type (the text is the type, never a payee), and "Investment accounts, both sides summed" sets the bank's trade legs and other rows beside MoneyWiz's buys and sells, other rows and balance before the period.
17. **Categories.** Use the existing **Fix categories** view for weekly review.
    Show each matched merchant and description privately. A PayPal hint
    needs one payment in the same currency for the same signed amount up to
    five days before settlement, with no competing debit. This hint never
    changes matching or the category. For a .com/bill domain, the private list
    counts earlier labels in the same currency and direction, excluding tracked
    automatic assignments. Same-price counts cannot identify the product.
    Ask about the seller in Cashcast as described in weekly step 2d.
    If an earlier file blocks preview, run `bin/cashcast moneywiz edit --dry-run`.
    When all its edits are already done, `bin/cashcast moneywiz categorize --park-applied`
    preserves the original as a dated archive without staging suggestions.
    Retry Preview in the same tab. Leave pending edits untouched.
    Preview is read-only for MoneyWiz. A skipped edit needs review even if
    the command succeeds. Read the reason on the affected row. When income
    and expense share a name, use the picker to select the intended type.
    Only apply after reviewing the new preview and the backup prompt.

     Rows the sync adds get the category your own rows teach: for each payee, the category you used most, when it holds at least 60 % of that payee's rows. Words seen under 20 or more of your categories (card and point-of-sale prefixes) are skipped. Bank and engine guesses need a 75 % share, so they rarely decide. `bin/cashcast moneywiz categorize` does the same for synced rows with no category: it prints counts only and writes `inbox/moneywiz-edits.toml` (never over an existing one); `--dry-run` writes nothing. Apply it with `bin/cashcast moneywiz edit --dry-run`, then `bin/cashcast moneywiz edit`. Each row it categorizes goes into `data/moneywiz-categorized.json`: learning skips those rows, and a later run picks again when the rule now names another category. A row you move yourself is yours again. `--record-since <backup folder>` records the rows categorized since that backup (for runs made before the record existed). `bin/cashcast moneywiz categorize --check` hides every 5th row you categorized, predicts it from the rest, and prints the share of synced rows with a category and the most common misses (97 % on the owner's data, 2026-11-06; it was 86 % before stop words and the share floor). A local model (qwen3:14b) matched only 54 %, so the engine never guesses with one. A category whose own name holds a slash is matched whole; a name that fits both a slash name and a subcategory is refused, so `categorize` then writes `set_category_path = ["Food", "Dining/Eating Out"]`, the exact parts. Rows with no payee rule get a best guess: the category most used for the first payee word, else for the account and sign (99 % of synced rows on the owner's data, 2026-11-07). A path two categories share (income and expense) takes the type you used most for rows of the same sign on that path; with no clear winner the row is skipped and counted.

### weekly-sync

Run once a week: `bin/cashcast moneywiz weekly`. It does the same as `moneywiz sync`: it collects exports from Downloads, downloads fresh Wise statements, then sends what passes the gate. The report lists each export older than the `fetch.stale_days` setting ("Exports older than 6 days: Bank (ends 2026-11-03, downloaded 2026-11-08)"): its newest row and its newest download are both older than that. `fetch plan` uses the same limit; set it with `bin/cashcast config set fetch.stale_days 6`. An account whose every file comes from a crypto-only service (kinds `crypto` or `fx`: Kraken, Casa) uses `fetch.crypto_stale_days` instead (default 31: checked once a month). An account of a service in `fetch.monthly` is listed only after 35 days, and the line says ", monthly". An account with no activity since a recent download is current. Two downloads of one account that `[moneywiz.export_aliases]` joins ("chequing-activities-2026-11-08", "…-11-16") hold each shared row once. Download those (see `bin/cashcast connectors show <bank>`) and run it again.

### fix-listed-rows

1. Open `out/moneywiz-fixes.md`. Only you read it; agents do not.
2. For each row "in MoneyWiz, not at the bank", delete the duplicate or wait for it to post.
3. For each conflict, fix or delete the MoneyWiz row that is wrong. The next sync then pairs the rest.
4. For each row "sent before, not in MoneyWiz now": nothing to do if you deleted it on purpose; otherwise run `bin/cashcast moneywiz sync --resend`.
5. For each row "no category yet", set a category in MoneyWiz (the guess column is a hint).
6. With `fixes = "list"` only: for each amount that differs, edit the MoneyWiz row to the bank amount.
7. Verify: run `bin/cashcast moneywiz sync --dry-run`. It shows 0 amounts differ, 0 rows only in MoneyWiz and 0 conflicts.

### export-csv

1. Open MoneyWiz, click the Bank (Accounts) icon, and choose **File > Export**.
2. Select all accounts and the date range. Pick **CSV**, and keep the default date format and encoding.
3. Keep the app language in English, so the headers are in English.
4. Save it into `private/users/<you>/inbox/`. With a MoneyWiz CSV in the inbox, `import` does not read the database as well, until the database holds newer rows for the CSV's accounts: then `import` reads those accounts, and every account the forecast's `[accounts]` names (not excluded), from the database and leaves the CSV out. After you rename an account in MoneyWiz, rename it in `[accounts]` and `[balances]` too.
5. Verify: the save dialog shows a `.csv` file name.

### export-report-csv

1. Open **Reports** and pick the report.
2. Click **Save report**, then **Export**, then **CSV**.
3. Save it into `private/users/<you>/inbox/`.

### refresh-bank-sync

1. Open the account list.
2. Use the app's refresh (sync) control for online-banking accounts.
3. Verify: each synced account shows today's date as the last update.
4. If an account shows a connection error, you reconnect it. The agent does not type bank passwords.

### edit-in-place

Changes existing rows (amount, category, payee, memo), opening balances, whether an account is archived or counted in net worth, and categories (add, rename, delete) through MoneyWiz's own Core Data model ([decision 0007](../../docs/decisions/0007-moneywiz-edits.md)).

1. Write the edits into `private/users/<you>/inbox/moneywiz-edits.toml`. Name each row the way you see it in MoneyWiz; add `text` (part of the payee) when two rows share a date and amount:

   ```toml
   [[row]]
   account = "Chequing"         # the MoneyWiz account name
   date = "2026-09-02"
   amount = -40.00              # the amount MoneyWiz shows now
   set_amount = -45.00          # any of: set_amount, set_category, set_payee, set_memo
   set_category = "Food/Groceries"
   # delete = true               # instead of set_*: remove a row no bank row backs (never a transfer)
   # copy_of = "…"               # with delete (the web page writes it): the gid of the row that stays.
   #                             # The bank proof is computed again; no proof, no delete.
   # transfer_with = "Savings"   # instead of set_*: join this row with its equal and opposite plain row
   # other_gid = "…"             # with transfer_with: join exactly this row (not the closest one)
   # relink_from = "Savings"     # this row is the real other side of a transfer out of that account:
   # gid = "…"                   # this row, other_gid = the withdrawal, false_gid = the deposit
   # false_gid = "…"             # it is linked to now (removed). Needs bank proof; else refused.
   #                             # in that account (same currency, at most 4 days apart) into one real
   #                             # transfer. No such row: the edit is refused and nothing changes.

   [[category]]
   add = "Food/Coffee"
   # kind = "expense"            # or "income": needed when the parent's name is both an income and an expense category

   [[category]]
   rename = "Food/Groceries"
   to = "Grocery stores"

   [[category]]
   delete = "Old"
   move_to = "Food/Coffee"      # where its rows go; needed when rows use it

   [[category]]
   delete_path = ["Food", "Dining", "Out"]   # exact parts, for a name with a slash
   kind = "income"                           # which of two categories of one path goes
   move_to_path = ["Food", "Dining/Out"]
   move_kind = "expense"
   ```

   `moneywiz edit --expect-edits <digest>` applies only the files the web page previewed (the page passes it); any other file changes nothing.

   MoneyWiz can create missing categories from a sync link. Cashcast includes a category only when every level exists under the right parent and has one match for the row's type. It skips empty names and names with a slash or spaces at either end. A short name can identify a subcategory only when it points to one branch. If the path fails these checks, sync sends the row without a category. It never substitutes another branch or a learned guess for a rejected path. Use `moneywiz categorize` to assign an existing category by its exact parts.

   **Matching purchases.** Fix categories keeps each MoneyWiz transaction ID through preview, apply and undo. Two rows may have the same date, amount and merchant. Choose each separately. If an older choice could apply to either row, review both before previewing again. A refused change remains open.

   A `set_category` edit with no `text` that matches two rows picks the one with no category yet. `set_category_kind = "expense"` (or `"income"`) picks between two categories that share a path. To keep the edits file out of the inbox (an agent may not write there), point `CASHCAST_MONEYWIZ_EDITS=<path>` at it.

   **Move every row of a vendor to one category.** A `[[recategorize]]` block moves each expense, income or refund row since a day whose payee, memo, or paired bank row text holds one of the words (case-insensitive). Transfers stay. The bank text counts because a row you typed by hand keeps your own payee. The preview prints how many rows each word matched, so a word that matches too much shows up. Words are tried in order, so each row counts once. An earlier `[[row]]` or `[[recategorize]]` edit of the same row wins.

   Limits: a word matches inside other words ("ink" matches "drinks"), so use whole vendor names, never a short word like "ai". It cannot find a row whose payee names no listed vendor and that no bank row pairs one to one (an old hand-typed row, or one in an account with no export). Vendors you do not list are not found: open the category in MoneyWiz once and add the ones you miss. With no exports in the inbox, it matches MoneyWiz's own text only.

   ```toml
   [[category]]
   add = "Work/AI"

   [[recategorize]]
   words = ["anthropic", "openai", "github copilot"]
   exclude = []                 # rows holding any of these stay
   since = "2021-01-01"
   set_category = "Work/AI"
   ```

   A second preview reads "0 row changes (N already done)" (tests `recategorize_*` in `engine/tests/moneywiz_edit.rs`).

   **A row split over several categories** (review 1220b): the writer changes no category on it and does not delete it. A `[[row]]` with `set_category`, `set_category_path` or `delete = true` on such a row is a problem in the plan (test `a_row_edit_on_a_split_row_is_a_problem`). `[[refund_match]]` and the gift moves of `edit --fixes` skip it; the refund count lists it under "needs a choice (several categories)". The writer's clear path (`set_category = "none"`) also refuses a split row.

   **Narrow a `[[recategorize]]` rule** (2026-12-20). Optional keys; all that are given must hold, and with none the rule behaves as above:

   ```toml
   [[recategorize]]
   account = "Savings"                     # the MoneyWiz account name
   from_category = "Employer/Salary"       # the row's category now; "none" = rows with no category
   sign = "in"                             # "in" (money in) or "out"
   since = "2020-01-01"
   until = "2020-12-31"                    # last day, included
   words = ["interest"]                    # optional when a selector above is given
   whole_word = true                       # "vest" no longer matches "invest"
   set_category = "Investment/Interest"    # "none" clears the category (also in [[row]])
   ```

   With `set_category = "none"` the writer deletes the row's category assignments (Core Data); a row with none already counts as "already done". The preview prints `recategorize rule #N: X rows` and `rule #N in <account>: k rows` per rule (counts only; X includes rows already in the target). Tests `recategorize_selectors_must_all_hold`, `recategorize_whole_word_*`, `recategorize_none_clears_*`.
   **Move refunds to their purchase's category** (2026-12-20). A refund stays in the expense category of what it undoes. `[[refund_match]]` (`from_category` default "Return", `window_days` default 120, optional `since`) looks, for each positive plain row in `from_category`, for an earlier outflow in the window that is as large or larger. Payee words (4+ letters, common words like "refund" skipped; the paired bank text counts too) decide first; with no word match, the same account and the exact amount. One category among the fits moves the row there. Several categories, or no purchase, leave the row: the preview prints `refund match #N: R rows in Return: C clear, S needs a choice (several categories), P need a choice (no purchase)` and `refund match #N -> Category: k rows` (counts only). Tests `refund_match_*`.
   **Sun Life cash rows name who paid** (2026-12-20): a contribution's text is `<fund> (member)` or `<fund> (employer)` (test `sunlife_cash_rows_carry_who_paid_the_contribution`). The label stays out of the merge key (`sunlife_cash_row_key_ignores_who_paid`), so an old and a new download of one payroll row stay one row. A `[[recategorize]]` rule with `words = ["(member)"]` counts each kind.
2. Preview: `bin/cashcast moneywiz edit --dry-run`. It shows counts, and problems by edit number (no row matches, two rows match, a category does not exist).
3. Turn it on once: add `writer = "core-data"` under `[moneywiz]` in `cashcast.toml`. The first run builds the writer (it needs `xcode-select --install`). The engine uses the writer from its own checkout, so an engine run from the sync worktree with `CASHCAST_ROOT` set never reaches an older writer.
4. Run `bin/cashcast moneywiz edit`. It applies the edits to a copy of the database and checks the copy. The first time, it stops there and prints a `writer_checksum = "…"` line: add it under `[moneywiz]` to allow live edits for this MoneyWiz version.
5. Run it again. It quits MoneyWiz, backs the database up to `data/moneywiz-backups/`, writes the edits, checks them, and reopens MoneyWiz.
6. Verify: the report says "Verified N of N changes", and MoneyWiz sync shows **Up to Date**. The first time, also check one edited row on your phone.
7. To fix wrong amounts automatically, set `fixes = "edit"`: each `moneywiz sync` then edits them in place (and a wrong opening balance) instead of adding correction rows. `bin/cashcast moneywiz edit --fixes` does the same without a sync. Before changing an opening balance, the edit checks each pending broker trade through the balance date against the buys and sells it will write. If any are missing, it leaves that opening unchanged and reports why. A dividend and its reinvestment on that day leave the opening unchanged. It also marks every row MoneyWiz shows as pending (status 1) cleared, and the writer saves the broker trades it adds as cleared: without a status MoneyWiz lists them in a "Pending" block at the top of All transactions (owner, 2026-11-22; test `fixes_mark_pending_rows_cleared`).
8. `--fixes` also moves a matched row to the bank's day (`set_date = "YYYY-MM-DD"` does it by hand), folds every `cashcast fix #<row>` correction into the row it fixes and deletes it (a row with several corrections takes their sum in one run), deletes a row and its corrections when they sum to zero, and folds a `cashcast balance fix` row into the opening balance. A second run then has nothing to change (test `a_second_fix_run_changes_nothing`).
9. **Investments.** Map a MoneyWiz investment account to its broker files in `cashcast.toml`:

   ```toml
   [moneywiz.investments]
   "My TFSA" = "wealthsimple-activity-csv:TFSA"
   "Stock plan" = "etrade-benefit-rs:non-registered, etrade-gains-losses:non-registered"
   "Taxable" = "wealthsimple-activity-csv:non-registered:1234"   # last 4 of the account id
   ```

   `diagnose` then prints "Investments against the broker files" (shares per symbol on both sides, missing trades, last trade price) and the broker accounts nobody mapped. `moneywiz sync` links each mapped account to its broker's cash rows (deposits, dividends, fees; a Wealthsimple activity file, a Sun Life file by name) and sends them like a bank's; trade legs stay out, since the buy and sell rows carry them. Its "Broker trades" part lists, per account, the trades MoneyWiz lacks; `edit --fixes` adds them (Sunday step 2b runs it; test `wealthsimple_investment_accounts_sync_like_a_bank`). An activity file has no balance: when the gate holds the account ("no bank balance to check"), read the cash balance on the site and add it under `[moneywiz.balances]`. `edit --fixes` adds the missing buy and sell rows (symbol, shares, price, day) only when they make MoneyWiz's shares equal the broker's, every trade has a CAD amount, and no symbol's broker total is below zero (a file that starts partway through the history).
10. **Many downloads, one account.** Some banks name each download apart (TD names a CSV by its file). Join them in `cashcast.toml`; a key ending in `*` matches by prefix:

    ```toml
    [moneywiz.export_aliases]
    "td-credit-accountactivity*" = "Credit card …1234"
    ```

    Alias rows fill only the days the account's own files (the QFX) do not cover, so overlapping downloads count once.

    **A card balance with the wrong sign.** OFX writes a card's owed balance negative and a credit (the bank owes you) positive. TD's QFX follows this rule (checked 2026-12-22), so a positive TD card balance is a real credit: leave it alone. `owed_positive` is only for a bank that writes an owed balance positive. The inbox then flips the file balance of the listed cards; rows keep their sign (test `owed_positive_card_balance_is_flipped_to_owed`):

    ```toml
    [moneywiz]
    owed_positive = ["Credit card …1234"]
    ```

    Prove the sign before you list a card. Its rows must add up to an owed balance, and the bank's site must say "owed" for the same day. A positive number alone is not proof. Use the export account name the QFX gives (as `moneywiz status` lists it under "Follows export"), not an alias target. The flip is unconditional, so a listed card with a real credit reads as a debt.

    A Kraken ledger's `balance` column is the bank balance for `Kraken CAD` (and each fiat asset).

    **The bank always wins.** When your MoneyWiz entries are rough, add `bank_wins = true` under `[moneywiz]` (with `match = "loose"`). Every MoneyWiz row that no bank row pairs with in a synced period is then offset by the sync, and `edit --fixes` deletes the pair. A row you typed for several purchases (2 to 6 bank rows within a week that sum to it) also goes, and the bank's own rows are added, so every day's balance and every cent match the bank (test `bank_wins_replaces_a_lump_with_the_bank_rows_it_sums`). Without it, rows go only when the bank balance proves they stood in. A bank balance dated before the export's last row is still checked once nothing is left to change. An account that `[moneywiz.investments]` also maps leaves a ledger's trade legs to the investments fix, so trades never count twice. A stock plan account whose cash comes from E*TRADE statements keeps every correction instead (see the `etrade` playbook, `download-statements`); `edit --fixes` moves each kept correction to the day of the row it fixes (test `edit_fixes_dates_a_kept_correction_on_the_day_of_its_row`).

    **MoneyWiz is a mirror.** Every MoneyWiz row may be changed, moved or deleted to match the banks and brokers; hand-typed rows are never trusted (owner rule, 2026-11-08). To retire an old account, rename it (for example "Kraken old"), create the new one, and add `[moneywiz.merge]` with `"Kraken old" = "Kraken"`: `edit --fixes` moves every row in the new account's currency into it (both sides of a transfer stay linked) and deletes the old account's hand-typed trades when the new account shows a broker file. A forex account keeps its own currency on a holding; those rows count as cash. A coin transfer to another account goes with its other side (the broker file already has the old account's deposit or withdrawal); the other account keeps the movement as a plain row: a buy or sell with no cash in an investment or forex account, a deposit or withdrawal in a cash account. When the old account has no rows left, delete it in MoneyWiz. An account with no new home (for example an old EUR wallet) goes with `[moneywiz.retire]` `"Kraken old" = "EUR"`: every row is deleted, and each transfer leaves its other account a plain row. Broker trades write cash only in the account's own currency: coins moved in, out or swapped, and trades paid in USD or EUR, move no CAD (`trade_cash`); when a symbol's cash in MoneyWiz differs from that, the bank-wins fix replaces the symbol's trades (tests `merge_moves_rows_in_the_targets_currency_and_drops_hand_trades`, `trade_cash_moves_only_the_accounts_own_currency`).
11. **Archived accounts.** MoneyWiz drops every link sent to an archived account (Preferences, Archived Accounts), with no alert, so `moneywiz sync` warns "Archived in MoneyWiz, so MoneyWiz drops their links". Show the account first, sync, then archive it again: `bin/cashcast moneywiz edit --account NAME --archived no`, `bin/cashcast moneywiz sync`, then `--archived yes` (test `sync_warns_when_links_go_to_an_archived_account`).
12. **Net worth and archive flags for many accounts.** `bin/cashcast moneywiz status` shows each account's "Net worth" (MoneyWiz's "Include in Net Worth") and "Archived" flags. For one account: `bin/cashcast moneywiz edit --account NAME --net-worth no` (or `yes`; it combines with `--archived`). For many, list them in a TOML file outside the inbox and run `bin/cashcast moneywiz edit --accounts-file PATH --dry-run`, then without `--dry-run`. Every change goes in one plan and one MoneyWiz write:

    ```toml
    [[account]]
    name = "Old Wallet"   # the exact MoneyWiz account name
    net_worth = false     # leave it out of net worth (true counts it)
    archived = true       # optional; either key is enough
    ```

    A flag already as asked is counted ("N account flags already so"), not changed. A name MoneyWiz lacks or holds twice, a name listed twice, an entry with no flag, or any other key fails the whole file, and nothing is planned (tests `accounts_file_*` in `engine/tests/moneywiz_edit.rs`).
    **Payroll deductions as transfers.** A pension export holds the owner's own deductions and the employer's share as income rows. The owner's own share is not income. Under `[moneywiz.payroll_clearing]` map the pension account to a clearing account (`"Pension account" = "Payroll clearing"`). `edit --fixes` then turns each plain deposit labelled "(member)" into a transfer from the clearing account: the same day, amount, text and status, no category, so the pension balance does not change. The writer makes the clearing account when MoneyWiz lacks it (cash, the pension's currency, out of net worth and out of the group balance). "(employer)" rows stay income. A clearing account that already exists must be out of net worth: if it counts, the plan makes no transfer and names the account as a problem, because each payroll row would lower its balance (test `a_clearing_account_in_net_worth_is_a_problem_and_plans_nothing`). The new rows keep the plain row's status (a pending row stays pending). "Verified N of N" looks for the transfer in the pension account, from the named clearing account: the same day and amount in another account does not count (test `verify_wants_the_transfer_in_the_same_account_from_the_named_sender`). An old download labelled every payroll row "member", so a member row counts only on a day that also holds an employer row: any other member row is "unsure" and left alone. The dry run prints "Payroll rows: N to transfers, N unsure, N employer". The same writer step (a plain row to a transfer pair) clears an own move the sync left plain; the row's category assignments go with it.
13. If anything looks wrong: quit MoneyWiz, copy the newest folder in `data/moneywiz-backups/` back over the database, and open MoneyWiz. Before you do, turn off MoneyWiz sync on other devices, or they may send the edits back.

#### Repair only verified card payments

Use this when a chequing withdrawal is already a one-sided transfer and its credit card payment is a plain deposit. Cashcast checks both bank records and requires independent issuer evidence. The current rule recognizes CAD payments from TD chequing to a TD Visa. It skips ambiguous matches, corrections, pending entries, inactive accounts and conflicting links.

1. Run `bin/cashcast moneywiz edit --card-payments-only --dry-run`. Check the number of joins and any category removals.
2. Run `bin/cashcast moneywiz edit --card-payments-only --copy-only`. This tests the proposed links on a database copy.
3. After approval, run `bin/cashcast moneywiz edit --card-payments-only`. Cashcast rebuilds the plan and requires the same joins and summary as the successful copy test that day. It repeats the copy check, backs up MoneyWiz and verifies the saved links. No money moves.

The withdrawal keeps its own date and details. Replacing the deposit can drop a generic or imported category. This command leaves investment prices, other transfers and account settings alone. It refuses other edit flags and populated or alternate edit files. Each profile keeps one private copy-test receipt. A new copy test replaces it and a save attempt consumes it.

### Picking categories and transfers

In **Fix categories**, choose **New category** from the search list. Pick a parent, or select a type for a top-level category. **Create and select** queues the choice on this browser for this person. Undoing its last use removes the draft. **Preview changes** checks the whole batch. **Back up and apply** is the only confirmation for that batch.

- Compare paths including the parent. Case and whitespace changes do not justify a second path. Review similar names separately. Keep distinct meanings and income and expense types apart.
- For two tracked accounts, link only the exact other row. If it is missing, check the other account in **Bank sync**. Leave the choice open until the import shows the matching row.
- For an incoming gift earmarked for investing, choose **Gift received for investing**. For the outgoing movement choose **Sent to an untracked investment account**. Each choice assigns one category in MoneyWiz. Cashcast excludes these exact, direction-specific categories from MoneyWiz history earnings, spending and budget estimates. The balance still changes. MoneyWiz may include these categories in its own totals. Cashcast creates no holding or second account and makes no tax determination.

### manage-categories

In Cashcast, start in **Records → Categories**. The two columns show the actual
transactions in each category, including the ones in its subcategories. A
split shows the whole transaction amount. Use the full list for context
before changing the name.

**Category creation history** compares identities saved at the end of a
verified category migration. Older additions matched only by name and
categories created within two seconds of an import into them are possible
matches. Neither the sign of a transaction nor a Cashcast memo establishes
the creator. Check refunds against the original expense. Keep unclear
assignments separate. The same profile cannot apply a category plan while
a transaction edit uses the writer plan.

Keeps your income and expense categories tidy through numbered migrations, each with a computed rollback ([decision 0012](../../docs/decisions/0012-moneywiz-category-migrations.md)). It uses the same writer and safety steps as `edit-in-place`, so do steps 3 and 4 there once first.

1. See the live tree: `bin/cashcast moneywiz categories`. It lists each category with its type (income or expense), its rows, its income rows and its subcategories. It shows counts only.
2. Get suggestions: `bin/cashcast moneywiz categories suggest`. It writes `inbox/moneywiz-migrations/NNNN-suggested.toml` and lists why each change helps:
   - a category your `[budget]` or `[strategy.categories]` uses but MoneyWiz lacks: add it;
   - an expense category that holds mostly income rows (or the reverse): move those rows to a sibling of the right type with the same name, or a new one;
   - a near-duplicate (same name, or a top-level copy of the only subcategory with that name, with no rows of the other type): merge the smaller into the bigger;
   - a rarely used top-level category whose rows look like another one: move it under that one;
   - an empty category nothing uses: delete it. When MoneyWiz still links it to rows cashcast does not read (such as scheduled transactions), it only adds a note: a rollback could not bring those links back, so `migrate` refuses to delete it.

   **Category creation history** separates confirmed Cashcast additions, possible additions and unknown creators. The import count shows which transactions Cashcast added. It cannot establish who created a category. The evidence stays in the open page. Review any proposed repair separately. A positive amount can be a refund. A move filtered by sign uses the amount alone. Review split amounts individually before moving transactions.

   When two categories share a name, review them in **Categories**. Compare what each name represents, its transaction count and the subcategories under it. Cashcast shows up to three recent transactions for each name. Expand a short list or browse longer lists 20 at a time. Each example shows the date, signed amount and currency, account, description and full category path. For split transactions, the amount covers the entire transaction. These examples stay in the open review and never enter saved choices or drafts. Cashcast suggests renaming the less-used category when it can compare both totals, including all subcategories. A tie leaves the choice open. Check the old and new names before previewing. **Keep both names** leaves them unchanged. Changing a parent name also changes its children's paths. Cashcast reads the updated tree before offering changes to those children.
3. Open the file in your editor. Delete the `[[op]]` blocks you do not want, or change names. Do not edit `expect_tree`. To write your own, run `bin/cashcast moneywiz categories new --name merge-food` and fill it:

   ```toml
   [[op]]
   add = "Side income"
   kind = "income"              # top level only; subcategories take their parent's type

   [[op]]
   rename = "Food/Groceries"
   to = "Grocery stores"

   [[op]]
   move = "Shopping"            # moves its rows
   to = "Side income"
   only = "income"              # optional: only rows above 0 (or "expense")

   [[op]]
   delete = "Old"
   move_to = "Food"             # where its rows go
   ```

4. Preview: `bin/cashcast moneywiz categories migrate --dry-run`. It shows the counts, and refuses a file written for another tree ("changed since this migration was written"): suggest again or run `new`.
5. Apply: `bin/cashcast moneywiz categories migrate --yes`. Each pending file, in number order, is tested on a copy, then written with a backup, checked as a whole tree, and recorded in `data/moneywiz-migrations.json`.
6. Verify: `bin/cashcast moneywiz categories` shows the new tree and "N applied, 0 pending", and MoneyWiz sync shows **Up to Date**.
   The **Categories** view asks about shared names, missing categories, suggestions and specific warnings. MoneyWiz names with no budget match or other issue stay unchanged. **Review other names** lets you check each of them. **Back to main questions** returns to the remaining issues. Both reviews share one plan. **Back** lets you revise an answer. **Undo last answer** removes it, including a choice to keep a name. **Skip for now** defers it. This tab restores unpreviewed changes for the same person when the category tree and questions still match. Applying them clears the draft. **Keep** remembers the decision in this browser for this person while the issue stays the same. Use **Review kept choices** to reconsider.

   **Preview saved plan** checks a waiting plan without replacing it. To change a generated plan, review its suggestions first. **Replace suggestions and preview** replaces the generated draft with only the selected changes. Other pending plans stay protected. **Preview plan** checks a new draft. Preview never updates MoneyWiz. **Back up and apply** confirms the reviewed plan, tests it on a copy and shows the backup. If anything changes, preview again.
7. Undo the last migration: `bin/cashcast moneywiz categories rollback --yes` (or **Undo last change** in the Categories view). It applies the computed inverse the same safe way: categories come back, and every moved row goes back by its id. Run it again to undo the one before.
8. If the rollback says the categories changed since, undo your own change in MoneyWiz first, or as the last resort restore the backup it names (step 8 of `edit-in-place`).

### set-budgets

1. Run `bin/cashcast moneywiz budgets --category A,B` with the categories the
   owner picks: only spending they choose (not rent, bills or taxes).
2. Read "Typical month" against "Per month": a big gap means a few large
   costs. Ask about an outlier subcategory before using its total.
3. Propose each target and wait for the owner's yes (a settings change).
4. In MoneyWiz: File > New Expense Budget. Name, the monthly amount, Select
   Categories (the top category and its subcategories), monthly, rollover on.
   The writer does not create budgets: MoneyWiz keeps a derived spent link per
   transaction (`TransactionBudgetLink`) that only the app computes.
   An agent can fill the name and amount (background accessibility), but not
   the Select Categories list or the budget's More menu: both close at once, and
   full-screen clicks do not register there. Fill what you can, then hand the
   owner the category ticks, rollover and Save. Some categories exist twice:
   tick the copy that holds transactions.
5. Check: run `bin/cashcast moneywiz budgets --check`. Every budget must read
   "counts every row". A budget counts a row only when its category is ticked
   and its account is linked, so a card opened later or a new subcategory
   drops out without a warning. Compare "Spent (the budget's accounts)" with
   the Budgets tab. The Budgets tab lists each one with this month's spend. To confirm
   on disk, count `Z_ENT = 19` rows in `ZSYNCOBJECT` read-only (`mode=ro`);
   `ZNAME1` is the name, `ZOPENINGBALANCE1` the monthly amount and
   `ZISPERIODMONEYTRANSFERENABLED = 1` means rollover is on.

6. Fix a budget through the writer, not the app: `bin/cashcast moneywiz budgets --fix --dry-run` lists
   each budget with a parent or subcategory that holds rows but is not ticked (counts and budget names only),
   and each budget named in `[moneywiz.budgets] delete = ["NAME"]` in `cashcast.toml` (a budget with no
   category and no account, for example). `bin/cashcast moneywiz budgets --fix` applies it the same safe
   way as `edit`: a test on a copy, a backup, the write through Core Data, then "Verified N of N budget
   changes". Run `moneywiz budgets --check` after: every budget must read "counts every row". It ticks only
   the expense copy of a category and never changes a budget's accounts, amount or rollover.
7. MoneyWiz syncs budgets to the owner's other devices. After a fix, open MoneyWiz and look for **Sync:
   Up to Date**, then open the Budgets tab on the Mac and on a second device. A deleted budget must be gone
   and a ticked category must show on both. If a device still shows the old budget, wait for the sync, and
   report it instead of ticking the list by hand.

### probe-edit-paths

1. Open MoneyWiz.
2. Run `bin/cashcast moneywiz probe --ui` in Terminal. The first run may ask you to give Terminal Accessibility access in System Settings > Privacy & Security > Accessibility.
3. It reads the app bundle and the shape of the MoneyWiz window, never your ledger, and prints which ways in can edit rows and categories: AppleScript, Shortcuts, the Core Data writer from moneywiz-tools, or the window itself.
4. Verify: the report ends with a "Best way in" line. Paste the table to your agent; it holds no amounts or names.

### check-account-balances

1. Run `bin/cashcast moneywiz sync --dry-run`. Its last column compares each MoneyWiz balance with the bank's.
2. A difference with no listed row usually means a wrong opening balance. The sync adds one balance correction for it (with `fixes = "edit"` it edits the opening balance; with `fixes = "list"` it does neither).

## Limits

- The URL scheme can create rows but cannot edit or delete them. With the default `fixes = "adjust"`, a wrong amount gets a correction row next to it. `edit-in-place` above changes rows instead.
- **The in-place writer is not tested on a real MoneyWiz store yet.** It refuses a model checksum you did not allow, tests every run on a copy first, and keeps a backup. It does not change amounts of transfers, foreign-currency rows or split rows; with `fixes = "edit"`, the sync adds a correction row for those instead. Whether MoneyWiz's sync carries edits to other devices is unproven until you check.
- **Category migrations are not tested on a real MoneyWiz store yet.** The types come from the `type` column (1 expense, 2 income, as in moneywiz-api); check that `moneywiz categories` shows them right. A split row cannot move to another category; the test on a copy stops it.
- **Not tested on a real MoneyWiz store yet.** Database columns differ between MoneyWiz versions. cashcast picks them by entity name and refuses a layout it does not know.
- The transfer link's `date` and `description` parameters are not in MoneyWiz's documentation. If MoneyWiz ignores them, the transfer gets today's date.

## Sources

- https://help.wiz.money/en/articles/4525440-url-schemas
- https://help.wiz.money/en/articles/5816620-moving-data-files-between-moneywiz-versions
- https://github.com/ileodo/moneywiz-api (schema reader)
- https://github.com/marcomc/moneywiz-tools (why raw SQL writes are unsafe)
- https://github.com/ileodo/moneywiz-api/blob/main/src/moneywiz_api/model/category.py (category type: 1 expenses, 2 income)
- https://help.wiz.money/en/articles/5338397-about-manual-data-import
- https://wiz.money/

Last checked: 2026-11-01

### site-balances

Some exports carry no balance (investment cash, Sun Life, a savings account typed by hand). Read the balance on the site and save it in `private/cashcast.toml`:

```toml
[moneywiz.balances]
"MoneyWiz account name" = "AMOUNT@YYYY-MM-DD"
```

The sync then checks that account against it, and `moneywiz edit --fixes` sets its opening balance so MoneyWiz ends on that amount on that day. A site balance also beats an export's own running balance when its day is the same or later: use it when a file starts too high and the live site shows a different balance (Wise, 2026-12-06; test `a_newer_site_balance_beats_the_file_running_balance`). An older site balance loses to the file.

### investment-rows

`moneywiz diagnose` pairs each broker trade with one MoneyWiz row. Exact pairs (same day, shares and cash) go first, then rows typed by hand (a few days or 2 % off). "Rows off" counts loose pairs; with `bank_wins`, `edit --fixes` replaces them with the broker's rows, so gains match the broker. A Kraken sale's cash is its proceeds less the fee, as the Kraken cash export holds it (test `a_kraken_sell_moves_its_proceeds_less_the_fee`). Exact pairs may each be up to 0.0001 shares apart, so a symbol whose MoneyWiz total differs from the broker's by more than 0.00001 is also rewritten from the broker's trades. Mappings that take trades from more than one broker account are listed with their id ends.

### site-holdings

A crypto vault's files can miss network fees, so its shares drift from what the app shows. Save the number you read:

```toml
[moneywiz.holdings]
"Casa" = "BTC:1.0@2026-11-08"   # SYMBOL:SHARES@YYYY-MM-DD
```

`diagnose` and `edit --fixes` add one fee trade (no cash) so the broker side, and then MoneyWiz, end at that number. The fee trade carries the price of the latest broker trade, because MoneyWiz values a holding at its newest trade's price (a CAD 0 price showed the account at CAD 0).

### holding-openings

A MoneyWiz holding can carry opening shares (`openningNumberOfShares`), which MoneyWiz adds to its buy and sell rows. `diagnose` counts them on the MoneyWiz side. When the account has a broker file, or is an old account in `[moneywiz.merge]`, `edit --fixes` sets them to 0, since the broker file holds every trade. With consent `net:market-data` it also sets each holding's price per share to the market price (in the account's currency), or to the broker's last trade when there is no quote, so MoneyWiz shows the same value as `diagnose` (test `fixes_zero_a_holdings_opening_shares`). The Sunday sync runs it.

A holding whose listing gives no right price (Wealthsimple's `GOLD` is gold by the unit, but Yahoo's GOLD is a mining share) takes a price read on the broker's site, with no consent needed:

```toml
[moneywiz.prices]
"GOLD" = "5207.00@2026-11-29"   # price per unit in the account's currency @ the day you read it
```

`edit --fixes` and `diagnose` use it before any quote (tests `set_price_reads_a_price_read_on_the_site`, `report_values_a_set_price_before_any_quote`). Names match by words, so one line also prices an older holding of the same fund whose name uses non-breaking spaces (test `set_price_matches_a_name_with_non_breaking_spaces`). MoneyWiz refreshes quotes by the holding's bare symbol and ignores its symbol alias (BTC read as a US bitcoin fund, GOLD as a US company). So `edit --fixes` also renames a holding of a tracked account: to its listing (`XIC` → `XIC.TO`, `BTC` → `BTC-CAD`), so MoneyWiz's own quote is right every day, or, when it has a price read on the site, to `GOLD (no quote)`, so MoneyWiz leaves the price alone. cashcast and the writer treat the renamed holding as the broker's symbol (tests `quote_symbol_names_the_listing_moneywiz_must_quote`, `fixes_zero_a_holdings_opening_shares` rename step). A holding whose `[moneywiz.tickers]` listing is not the symbol plus `.TO` or `-CAD` (such as `TON` → `TON11419-USD`) is renamed to `TON (no quote)`, and cashcast prices it from that listing. A listing with no live quote (`SPY.TO` does not exist) is renamed to `SPY (no quote)` too, so MoneyWiz keeps the price cashcast sets (test `a_listing_with_no_live_quote_gets_a_name_moneywiz_cannot_quote`). A fund name never gets a mark: names with spaces (non-breaking ones too) are left alone, and a mark an older run put on one is taken off (test `quote_symbol_gives_a_fund_name_its_name_back`). A US share held in a CAD account (Wealthsimple's AAPL, NVDA, ANT) keeps its US listing: when the bare symbol's quote, in the account's currency, is nearer the broker's last trade than the `.TO` quote (AAPL.TO is a CDR at about a seventh of the price), cashcast uses the US listing, and a holding an older run renamed to `AAPL.TO` goes back to `AAPL` (test `a_us_share_in_a_cad_account_keeps_its_us_listing`). Update the price when you read the site again.

### rows-without-category

`bin/cashcast moneywiz categorize --dry-run --list` first shows each row it would categorize (day, account, amount, payee, suggested category, where the guess came from), so an agent can ask about one row at a time. It also lists the synced rows with no category found (day, account, amount, payee; private, only on your screen) and each row's possible other side: a row in another account with the opposite amount (within 1 %) within 10 days. A row with an other side is a transfer and needs no category. A row that reads like a transfer ("TRANSFER", "E-TRANSFER", "WITHDRAWAL", a card payment) gets no category from `categorize`, its best guess, or the sync (test `transfer_rows_get_no_spending_category`). To set a category on one of two identical rows, add `nth = 1` (or 2, …) to its `[[row]]` block in `moneywiz-edits.toml`.

When every pick is skipped (two rows that look the same, or a name like "Other" that several categories share), `categorize` writes no edits file and says so; set those rows in MoneyWiz.

### Quit after a completed ledger transfer

When the last imported entry is a transfer, MoneyWiz can leave a success
alert open and refuse to quit (-128). Check the app and the alert together.
Only acknowledge **Successful transfer between …** with two **Open** choices
and one **OK**. Click **OK** and confirm the alert is gone. Choose MoneyWiz →
Quit MoneyWiz. Check that the process exited before running
`bin/cashcast moneywiz sync --dry-run`. Never resend based on a quit error.
Leave warnings, edit prompts and unrecognized dialogs for the owner.

## Review changes once

**Fix categories** starts with all groups. Use the group filter to focus on one reason. Return to the same browser, address, port and Cashcast person to recover draft transaction picks. Cashcast checks each row again before restoring a pick. Account picks and links from transfer cards last only while this view stays open.

1. Select **Preview changes**. Wait for **Preview ready** or a reason to review a row. Preview checks the staged changes without updating MoneyWiz. Cancel keeps your choices. Editing a choice or changing the file requires another preview.
2. Check the summary. Choose **Back up and apply** once to update MoneyWiz. For choices that only affect Cashcast, choose **Save decisions**.
3. Wait for **Changes verified and saved**. Only a fully verified run lets Cashcast remember the confirmed category for a row. Partial or unverified changes need review in MoneyWiz before another attempt. If saving the decisions fails after verification, choose **Retry saving decisions**. This only saves the review record in Cashcast.

In **Bank sync**, **Send to MoneyWiz** sends only the batch shown. Account holds include statement corrections. Recheck a changed batch before sending. The full sync estimate includes deferred work. Collect new exports and review in-place repairs separately.

**Hypothesis** Repeated prompts after preview and missing choices in the picker make a correction hard to finish. One explicit write action per reviewed batch will let the owner create or reuse a category and resolve a transfer in place. A dated first step will distinguish confirmed payments from incomplete scenarios.

**Measurement** Run `scripts/check.sh` with synthetic browser and engine cases for category creation, matching, outside accounts, payments and MoneyWiz confirmation.

**Success** One confirmation per preview, zero duplicate paths within a type, zero unverified actions presented as ready, zero writes on cancel and zero failed checks.

**Pivot** Stop the write path on one stale preview, ambiguous category or failed verification. Revise the design if any reviewed batch still requires more than one confirmation.

**Anchor** US-14, US-41, decisions 0007 and 0012, and the bank-balances action list.
