# Weekly actions

Hypothesis (GQM, Basili et al. 1994). The command mixes a full payoff scenario with dated card targets and buries the owner's work. Separating decisions from evidence should let the reader identify today's moves and the rest of the week without reading the audit.

1. Reproduce the missing instructions with tests/repo/weekly-expectations.sh.
2. Align the command, weekly skill and bank skill. Check a synthetic week with an uncovered bill, autopay, an unknown bill and a blocked top-up.
3. Check the private page against dated tasks. Run scripts/check.sh.

Measurement: bash tests/repo/weekly-expectations.sh and the weekly rubric.
Success: both entry paths pass, all four cases correct, zero duplicate or unfunded moves.
Pivot: one missed case or contradictory action requires a revised procedure.
Anchor: commands/cashcast-weekly.md results 3 and 7, skills/bank-balances/SKILL.md.
