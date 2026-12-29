---
name: monthly-review
description: Runs a full monthly session in Cashcast. Use for "monthly session", "monthly review", "money review" or a month-end reminder. Skip for a single question about one card.
---

# Monthly review

Follow `commands/cashcast-monthly.md` from the start. Complete the weekly
session, close the month and work through `bin/cashcast review` in the same
run. Check bank facts automatically using approved evidence and current provider
reads. Never ask the owner to look up or enter a balance or status. Retry
missing reads, keep the hold when proof is incomplete and continue other work.
Ask only for required sign-ins, permissions, owner decisions and approvals.

Resolve monthly checks automatically from current records. No manual checkmarks
are required. Keep unavailable evidence separate from owner decisions. Recheck
the result after a change. A completed visit never proves a payment.

Carry the owner's confidence threshold through the weekly and monthly checks.
Apply the rule in `.claude/skills/cashcast/SKILL.md` to each decision.
Keep every month-end reconciliation and approval requirement.

Finish in the Cashcast UI with dated actions, the forecast, the investment
strategy and the next review date. Only the owner moves money. Prepare both
local previews without asking for a preference. Use `bin/cashcast reminders preview`
and `bin/cashcast calendar preview`. Show the changes. Get explicit approval
in chat before syncing either app.
