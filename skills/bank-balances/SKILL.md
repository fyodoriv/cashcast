---
name: bank-balances
description: Check live bank and card balances, statement coverage and funding before recommending transfers or card payments. Use for weekly actions, payment questions and monthly paydowns. Never send money.
---

# Bank balances and transfers

You read balances; the code plans; the person sends every e-Transfer.

## 1. Before you start

1. `bin/cashcast consent list`: reading bank pages needs `agent:browser-read`
   (1 day), and the plan needs `agent:strategy`. Missing? Give the person the
   `bin/cashcast consent grant SCOPE` line for their own Terminal. Continue
   other approved work while access is pending.
2. Read the ids from the person's `profile.toml`: `[[banking.accounts]]` (each
   with `keep`) and `[[wallet.cards]]` (each with `target`). `[transfers]` sets
   `hub` (the account that funds the others), `daily_limit` (default 3000
   per sending account) and `buffer` (a safety margin above `keep`, in
   percent: default 5, at most 20).

Savings accounts (`kind = "savings"`) are read like any bank: pass each
balance as `--balance SAVINGS_ID=AMOUNT`. The plan draws on a short bank's own
savings first (same bank, instant, free), and sweeps idle chequing cash into a
`use = "sweep"` account when the yearly gain passes `min_sweep_gain`. It never
touches `use = "never"` accounts (a savings account the person keeps apart stays `never`:
it still counts as cash, but not toward investing). Each suggested move is a task for the
person. A short hub is paid before any sweep. Fix any "Check your profile" line
first: a missing or mistyped `use` counts as `never`. An unknown key, a repeated
id or a wrong type stops the plan and names the entry: fix the profile, do not guess.
A savings account needs `kind = "savings"`: without it, a savings-only key or the
word "saving" in the id, name, bank or `moneywiz` also stops the plan. Always write
`kind` on a savings account. An entry with no `kind` and no savings word is a
chequing account, and the plan will move its money. Check the bank's current rate before a sweep. A `status = "planned"` account is
one the person has not opened: never count its balance and never move money to
it; the reserve section turns it into one "open a new savings account" task.

## 1b. Scripted balances first

When `fetch.scripts` is on (`bin/cashcast config show`), run
`bin/cashcast fetch run` first (needs `actions:site-fetch`). Each balance that
equals its own download is saved, and `bin/cashcast transfers` with no
`--balance` uses them. For a balance marked "read on the site, no file to
compare", look for a second source before using it. Reuse approved records
and current provider reads. Never ask the owner to look up or enter bank facts.
If proof is missing or conflicts, keep the hold and retry only the affected read.
A balance with no file (page-only, or a card with no file or no sign) is also
used when MoneyWiz agrees to the cent. So import the downloads and sync MoneyWiz
first. Use the profile entry's `moneywiz` name when set. A card without that
name can also use a unique exact link from its `accounts` export names through
`[moneywiz.accounts]` to an active CAD credit card with a posted transaction.
Never type a balance into MoneyWiz from the same site read to make them agree.
A balance of zero also
needs at least one row in that MoneyWiz account.
An account whose last read was refused is never filled from a recorded balance of
that day or older, also when that read was on an earlier day. The plan names it
under "Not checked" with the reason. Retry the read and verify the result.
`weekly --status` keeps "Card balances verified" open for each card of a bank in
`fetch.scripts` that its last run did not read, or read more than 7 days ago
(35 for a `fetch.monthly` bank). Run `bin/cashcast fetch run` for it. Only
CIBC, Scotiabank, TD and Wealthsimple scripts read cards.
A typed `--balance` is added to the saved ones and wins for its own id; the plan
ends with which were read by the run and which were typed. An account with no
balance sends nothing, and a hub with none gets nothing back; a deposit into a
savings account needs no balance of that account. "The plan is not complete"
means a needed balance is missing: see "Not checked". This includes every card
in `[[wallet.cards]]`, also when the plan has moves. Read missing balances. Do not
call the accounts fine while the plan says so. Do not repeat a completed download. With browser consent and the
person's approval, use an existing authorized session to check missing
statement fields even after a successful export. If the session closed,
identify the missing fields before requesting a new sign-in. Do not mark
a bill covered on the strength of a balance check.

## 2. Read each bank

For attended weekly and monthly runs use the weekly batch and reuse ready sessions.
For each active card, collect these fields before sign-out, with source and
as-of date. A successful download alone does not establish statement coverage.

- Posted balance, pending charges, remaining statement balance, minimum due
  and issuer due date. Distinguish an original statement from a remaining bill.
- Payments already credited, scheduled payments and autopay amount, date,
  status and funding account. Check whether manual payments change autopay.
- Available chequing funds, holds and upcoming debits through the next review.

Use approved read-only views. If a script lacks these fields, use an authorized
statement or the card payment summary while signed in. Never enter a payment
form. Mark missing fields unknown. Give the next automatic check and its date.
A previous session supports a dated recap only. Do not renew its timestamp.
Verify funding independently against the chequing account. Only a validated
Covered or No action decision dated today with an exact card subject can
confirm its review status. A text label never proves a payment posted.

For each bank in the profile:

1. Reuse authorized access first. For a required sign-in, open the provider's
   `login_url` (`bin/cashcast connectors show SERVICE`). The person signs in.
   Never type a password or a code.
2. Follow the playbook's `read-balances` action
   (`connectors/playbooks/<id>.md`; Wise: `check-balances`). Wise's bot
   check often blocks an embedded browser: prefer
   `bin/cashcast api balances wise` (needs `actions:api` and
   `CASHCAST_WISE_TOKEN`), and pass its CAD line as the profile's Wise account.
3. Verify the issuer's sign. A negative or parenthesized amount with full available credit
   can be a credit balance. Check the latest payment, purchase and running balance.
   A purchase that makes the negative balance less negative uses up credit.
   Never convert a credit to debt by taking the absolute value. If signs disagree,
   hold the payment and any related funding. Offset a verified existing credit
   against planned prepayments. Do not add pending amounts twice.
   Note each balance against its profile id. A card balance is what is owed
   now. Do not copy account or card numbers anywhere.
4. A bank that will not load after two tries: skip it and say so. The plan
   lists it under "Not checked".

## 3. Plan

```bash
bin/cashcast transfers --balance ID=AMOUNT --balance ID=AMOUNT ...
```

Give current verified balances only. The engine models a full payoff.
Treat this as a scenario until reconciled with the dated tasks. The engine:

- pays each card that owes more than its `target` in full ("current
  balance", one tap, the longest time until the next paydown), the hub's own
  card too; a card in credit is left alone (pass it as a negative balance);
- funds a bank only when its card payment would take it below `keep`, then
  to `keep` plus `buffer` %; a bank above `keep` gets no top-up;
- sends a bank's surplus straight to a short bank when it covers the whole
  need (one move, not two), else back to the hub (rounded down);
- keeps each sending account at or under `daily_limit` a day, so a big gap
  spreads over days;
- rounds to whole dollars that are easy to type (555, 500, 1500), at most
  10 % (or $50) off.

## 4. Build the action list

Read `bin/cashcast tasks`, the profile targets and applicable task notes.
For each card reconcile these three decisions in order.

1. **Bill.** Start with what remains unpaid. Subtract only confirmed payments
   that will arrive on time and are not already reflected. Never subtract a
   posted payment twice. A fully covered bill needs no manual payment.
   For an uncovered bill show the shortfall, funding source, issuer deadline
   and when to act given processing time. If coverage is unknown, state which
   source you will recheck and when. Never assume zero.
   Flag a funding conflict immediately. A reserve hold cannot defer a bill.
2. **Optional paydown.** Label the target date separately from the due date.
   Use the positive excess of posted debt over target after accounting once
   for payments before close. Keep pending purchases separate. Recompute
   after posting. Do not stack this with a full payoff. For rent prepayment
   verify the active card, actual next charge and existing credits separately.
3. **Funding.** In date order, show source → destination, amount, currency
   and running balance after each move. Count incoming funds only once cleared.
   Respect each minimum, reserve, daily limit and scheduled debit. If funding
   fails, hold optional moves, show the gap and trigger to retry. For a bill
   at risk, show the urgent funding check even when the forecast is blocked.

Treat **Wait for pay** and **Hold** as funding checks. Name the accounts,
the shortfall and the condition to check next. If the card balance check
is missing, open or out of date, show **Check** before any manual payment.
A full-balance estimate can overlap with a scheduled debit.

### First screen and chat

- **Today** with local date. Lead with the first action. Label manual steps as yours to do.
  State that the agent cannot pay or schedule money. Give one decision
  per active card and each transfer route. Use Pay, Already covered, Check,
  Hold or No action. Show confirmed payments separately from optional amounts.
  Give a zero only for a known zero in that category. Never total unknowns.
- **Rest of this week** through Sunday, sorted by date. On Sunday include the
  coming Monday through Sunday. Include non-money tasks, overdue work still
  relevant, and what completes each item. Put next week in a separate preview.
- Put rejected scenarios, diagnostics and detailed evidence below the list.
  Never display a rejected amount as an instruction. If no action is due,
  state that and give the next review date.
- Before sharing, compare the page to every active card, open task and
  transfer route. Resolve contradictions, check arithmetic and verify that
  each action names who, when, where and what changes the decision. On update
  replace obsolete actions and move completed ones out of the checklist.
- Include dated tasks for later moves in the local preview. Prepare Reminders
  and Calendar without asking for a preference. Get explicit approval for the
  exact changes before an external sync. Never schedule the money move.

Never send, schedule or approve an e-Transfer. Never put balances in git,
memory or notes.
