# Wealthsimple playbook

## Before you start

- You need a Wealthsimple sign-in and a computer. CSV downloads work on the web, not in the app.
- The agent never types passwords or 2FA codes. You sign in yourself, or your password manager fills them after you approve.
- The agent never moves money, buys or sells.

## Export your data

**Rule:** every Wealthsimple export (CSV or ZIP) goes straight into
`private/inbox/` (or `private/users/<you>/inbox/`). Unzip ZIPs there and keep
the file names. Then run `bin/cashcast import`. Never leave exports in
`~/Downloads`.

Monthly statements (best for chequing and the credit card):

1. Sign in at https://my.wealthsimple.com/app/login.
2. Go to **Profile > Documents**.
3. Under **Filters**, pick the account and the monthly statement type.
4. Click **Download CSV** next to each month. For many months, use **Generate document** to get a ZIP.
5. Save the CSVs into `private/users/<you>/inbox/`.

Activity export (one or more files):

1. Open the **Activity** tab.
2. Filter by account and set a custom date range.
3. Click **Download CSV**.
4. Save it into `private/users/<you>/inbox/`.

## Actions

### download-monthly-statement-csv

First setup: download every month back to 24 months ago (or the account's first month) for each account: chequing, the credit card, TFSA, FHSA and each non-registered account. **Generate document** gives them as one ZIP; save the ZIP's CSV files into the inbox. Overlapping files are fine: the import drops duplicate rows.

1. Follow "Monthly statements" above.
2. Verify: the file name shows the account type and the month. Statements arrive by the 8th business day of the next month.

### download-activity-export

1. Follow "Activity export" above. Or use **Profile > Documents > Generate document > custom statement > CSV**.
2. Verify: the date range on screen matches. This file has no running cash balance.
3. If the script flags **export activity** or **name activity files**, run
   `bin/cashcast fetch shape wealthsimple`. Check the date and step first.
   A partial export keeps the files and records a masked page outline.
   Compare the account box count with the file count. The note distinguishes
   files with an unidentified account from extra files for an account already
   named. Neither result proves which account is missing.
4. Check coverage in Cashcast before retrying. Export only missing accounts
   or dates. Never assign files by download order. If the card page leaves
   the sign unclear, keep the payment on hold until you can confirm whether
   the balance is owed or in credit.

### set-card-autopay

1. Open the credit card > payments > recurring (automatic) payment.
2. Pick **Statement balance** (pays the last statement in full) or **Total balance** (also pays newer charges).
3. The paying account must be a Wealthsimple chequing account. Check that it has enough money on the due date.
4. Ask the user to confirm this exact change before clicking the final button.

### check-tfsa-rrsp-contributions

1. Select the TFSA. Scroll to **TFSA contributions**. Read the year-to-date total.
2. Do the same for the RRSP.
3. Tell the user: Wealthsimple counts only its own accounts and does not track room. For room, check CRA My Account (it can lag until spring).

### buy-etf

The agent does not do this. It creates a reminder for you with the amount and date.

### sweep-cash

The agent does not do this. It creates a reminder for you with the amount and date.

### read-investment-balances

1. Sign in at https://my.wealthsimple.com/ (the person signs in).
2. The home page lists each account with its value. Read every investment account: TFSA, RRSP, FHSA, non-registered (Personal), and Crypto.
3. Record the CAD accounts in one line: `bin/cashcast api record wealthsimple --set "TFSA=…,RRSP=…,FHSA=…,Personal=…,Crypto=…"`. Names with TFSA, RRSP, FHSA, RESP or Crypto in them land in that bucket; anything else is non-registered.
4. A USD account (for example a USD RRSP): record it in its own call with `--currency USD`, for example `--set "RRSP USD=…"`.
5. Never record an account number: a name with 4 or more digits in a row is refused.

### read-balances

1. Sign in at https://my.wealthsimple.com/ (the person signs in).
2. The home page lists each account. Open **Chequing** and read its available balance; open the credit card and read **Total balance** on its own page.
   The chequing **View account details** button can appear before its masked account number.
   The reader checks for one consistent ending before using the balance or naming the export.
   Use **Manage card** or **View card details** to identify the card without
   opening the control. Exclude pending amounts, reward balances and available
   credit. If the total is absent, leave it unverified. The total alone does
   not establish whether the balance is owed or in credit.
3. Report each as `--balance ID=AMOUNT` with the profile ids (for example `wealthsimple-chequing-premium`, `wealthsimple-visa-infinite-plus`). Do not report account numbers.

## API

Wealthsimple has no public API for clients. Use the CSV downloads.

## Sources

- https://help.wealthsimple.com/hc/en-ca/articles/360056580894-Find-your-monthly-statements
- https://help.wealthsimple.com/hc/en-ca/articles/35654428540571-Request-a-custom-statement
- https://help.wealthsimple.com/hc/en-ca/articles/39449252453019-View-your-account-activity-and-running-balance
- https://help.wealthsimple.com/hc/en-ca/articles/37750166795035-Review-and-download-your-credit-card-activities
- https://help.wealthsimple.com/hc/en-ca/articles/32840779706779
- https://help.wealthsimple.com/hc/en-ca/articles/32167106170523-View-your-TFSA-contributions

Last checked: 2026-10-18

## Scripted download (no AI on the page)

`bin/cashcast fetch run wealthsimple` runs these steps as a script: `fetchers/src/sites/wealthsimple.ts`, tested on synthetic pages in `fetchers/test/sites/wealthsimple/fixture.ts`. The agent sees only done, waiting or stopped with the step name. When this page changes, update the script and its fixture with this playbook; `bin/cashcast fetch shape wealthsimple` prints a masked outline of the page where it stopped (decision 0018).

Seen live on 2026-12-22 (owner's Chrome, already signed in at `/app/home`):

- **Sign-in:** passkey. The script notices the finished sign-in from the address (`my.wealthsimple.com`, `/app/home`) or the account landmark (Activity menu item with the Add account button).
- **Activity export:** menu item **Activity** > button **Download activities** > **CSV** (already chosen) > **Next** > checkbox **All accounts** > **Download CSV**. One click gave 3 files. The script keeps the files that arrive and names a gap when there are fewer than the account boxes. Each file is saved as `wealthsimple-chequing-activities-DATE.csv` or `wealthsimple-credit-card-activities-DATE.csv`, told from the file itself (its account column against the digits read on the chequing and card pages, or the card layout), never from the order. A file whose account is not told, or a second file for one account, is saved as `wealthsimple-activity-N-DATE.csv` and named as the gap `name activity files`; `fetch run` then says "saved, but the account is not known".
- **Monthly statements:** button **Profile and settings** > menu item **Documents** (`/app/docs`) > **Statements** > one **CSV** button per row. The script reads the month from the row or the header above it, saves the newest month's rows and names a gap when no month is readable.
- **Balances:** Home lists accounts as links with no text of their own; the name and amount are in the list item. Investments come in type groups (TFSA, FHSA, Non-registered, ...). The script records one total per type. A non-registered account with a nickname is never counted as Personal (one can be held for someone else); it is left out, and that is not a gap. Two accounts of one type without a nickname, or a type the script does not know, are the gap `read other investment balances`. Chequing and the card: no digits show on Home, so the script opens each one's own page. That page shows its last digits (`View account details` button; the card has `Manage card ••`) and its balance together. The engine keeps such a balance only for a service it lists by name (Wealthsimple), only when the site gave one account of that kind and no download covers it. A download that disagrees still refuses it. The report says "read on the site, no file to compare".
- **Money:** the rail has a transfers page, and account pages show Add money, Transfer money, Interac e-Transfer, wire and bank draft controls. The tab never opens `/transfer`, `/payments`, trade or funding paths and never clicks a control whose name says transfer, pay or send.
- **Savings accounts** (the Savings group under Spend and Save) are never opened or read.

Check the balance count before planning transfers.
