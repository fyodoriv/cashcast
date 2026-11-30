---
name: bill-cards
description: Moves each recurring bill or subscription to the credit card that earns the most on it. Lists every recurring bill from `bin/cashcast cards bills`, the card that pays it now and the best card (category, cash-back rate, cap and cap left), flags billers that take no card or charge a fee (rent through Chexy, CRA, utilities), shows the switches on a private local page, and after the person confirms the exact list adds one one-time reminder per switch. Use when the person asks "which card should pay my bills", "move my subscriptions to the best card", "am I paying Netflix with the right card", or "bill cards". Don't use for which card to use for a purchase now (use card-calendar or `cards now`), for unexpected charges (use `charges`), or to change a payment method or move money (the person does that).
---

# Bill cards

You find the switches and write the reminders. The person changes each
biller's card on file. Never change a payment method, never type a card
number, password or 2FA code, and never move money.

## 1. Before you start

- `bin/cashcast consent list`: the report needs `agent:strategy`. Missing?
  Give the person `bin/cashcast consent grant agent:strategy` for their own
  Terminal, then wait.
- Learn about data only from `bin/cashcast` output. Never open
  `private/inbox|data|out|docs`.

## 2. Read the bills

```bash
bin/cashcast cards bills
```

It joins the recurring series from `charges` with the card picks from
`cards now`. Each bill lands in one section:

| Section | Meaning | Reminder |
|---|---|---|
| Switch | a card pays it and another card earns at least $1 a year more | yes, one each |
| Check first | a bank account pays it; the best card is named | no, until the person says the biller takes cards with no fee |
| Do not switch | the biller takes no card, or charges a fee (`card = "no"` or `"fee"` in `knowledge/data/merchants.toml`), rent, tax | never |
| Already on the best card | nothing to do | no |

Caps: a switch notes "cap left" when the bill's year would pass the cap.
Mention it; the rate drops once the cap is used.

A biller the report gets wrong (a fee it does not know, a wrong category, a
missing "where to change"): add or fix its `[[merchants]]` entry with a
source and `confidence`, then rerun.

## 3. Show the list on a private page

The list names billers and amounts: it stays on this Mac.

1. Write one self-contained HTML page to
   `~/.local/state/cashcast/reports/bill-cards-YYYY-MM-DD.html` (mode 600).
   Lead with the switches: biller, how often, usual amount, card now (rate),
   card to move to (rate), gain a year, where to change it. Then "Check
   first", "Do not switch" with the reason, and "Already on the best card".
2. Open it in the person's Chrome: `open -a "Google Chrome" <file>`.
3. Ask in chat to confirm the exact list of switches, by biller and target
   card. Offer: all, some (name them), or none.

## 4. Add the reminders, only after the yes

1. Copy the confirmed `[[tasks]]` blocks from the report's "Reminders to add"
   into the person's `profile.toml` (rule 2 allows it). Each is one-time
   (`kind = "settings"`, no `every`): never a standing reminder.
2. Preview: `bin/cashcast reminders preview` shows what the list will get.
3. Sync: `bin/cashcast sync all` (it runs osascript: outside the agent
   sandbox, or give the person the command).
4. Report what landed in Reminders. When the person ticks a reminder, the
   task is done; the next `cards bills` shows the bill under "Already on the
   best card" once a new charge posts on it.

A "Check first" bill becomes a reminder only when the person says the biller
takes the card with no fee: add a block like the others, with the biller's
own "where to change".
