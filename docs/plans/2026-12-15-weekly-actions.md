# Weekly actions

Hypothesis (GQM, Basili et al. 1994). The command mixes a full payoff scenario with dated card targets and buries the owner's work. Separating decisions from evidence should let the reader identify today's moves and the rest of the week without reading the audit.

1. Reproduce the missing instructions with tests/repo/weekly-expectations.sh.
2. Align the command, weekly skill and bank skill. Check a synthetic week with an uncovered bill, autopay, an unknown bill and a blocked top-up.
3. Check the private page against dated tasks. Run scripts/check.sh.

Measurement: bash tests/repo/weekly-expectations.sh and the weekly rubric.
Success: both entry paths pass, all four cases correct, zero duplicate or unfunded moves.
Pivot: one missed case or contradictory action requires a revised procedure.
Anchor: commands/cashcast-weekly.md results 3 and 7, skills/bank-balances/SKILL.md.

## Visible decisions

Hypothesis. One large disclosure hides important work. Keep the forecast,
category repair, charge review and open decisions visible with no clicks.
Measurement. Run bash tests/repo/weekly-expectations.sh and inspect the
collapsed view of the local report. Success means four of four topics are
visible and zero actions require expansion. Pivot on any hidden decision.
Anchor. The weekly command, results 4–7.

## Chat review and account actions

Hypothesis. Conflicting automatic writes and unsigned card values produce
unreviewed categories and false payment instructions. Test both weekly entry
paths with bash tests/repo/weekly-expectations.sh. Require two of two paths
to ask about each decision, preserve unanswered items, capture workflow
corrections and reject a paydown on credit. Pivot on any missing safeguard.
Anchor. Weekly steps 2b and 2c and bank-balances section 4.
