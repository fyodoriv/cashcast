# Measured AI sorting, to June 2027

The number and its stop rules are in [VISION](../VISION.md), "The AI quality
track". People can only trust AI output that is measured.

| By | Number | What a visitor can see or run |
|---|---|---|
| 2027-01-31 | the rules' share of held-out made-up rows sorted right | the rows in the repo and one command that prints the score |
| 2027-03-31 | rules against a local model: right, wrong, seconds a row, model size | the same command with a model column, and a table of what each got wrong |
| 2027-06-30 | the same number for what ships | `moneywiz categorize` uses the model behind a setting, or a short note says why the rules stay |

Rules for the number:

- The rows are made up. No row, merchant list or total comes from a user's data.
- A person checks the rows before the model result counts. An agent never fills
  in a person's labels or choices.
- Held-out rows are scored, never tuned on.
- The model runs on this computer. Data never leaves it.

## What stops

- Review rounds whose only aim is a higher agent score.
- New hand-written judge cases before the existing ones have a person's labels
  or a live run.
- New extras in loyalty points, city comparison and results-page wording until
  the floor holds.

Bank downloads, the MoneyWiz sync, the forecast, every non-goal, every privacy
rule and every kill rule stay as they are.

## Task sort on 2026-12-22

Claimed work and tasks that wait on a person were left as they are.

- **Floor**: the open P1 and P2 tasks about wrong or missing money numbers,
  privacy, downloads, the sync, the forecast, tax and the gate.
- **AI quality track**: `evals-live-skill-output`, `judge-evals-agreement`, and
  the categorizer test set and local model tasks, filed with the test set.
- **Neither, moved to P3**: the 12 tasks marked `Moved` there.
- **Neither, left in place**: the other new features and tidy-ups.
