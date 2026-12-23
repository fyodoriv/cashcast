# Evals

Evals prove the assistant still does its job after a prompt, skill, or model change.

- `cases/`: one YAML file per skill, holding one or more cases as YAML
  documents (`---`), synthetic data only. Each case has the input, the
  expected outcome, and whether the assistant should act (`should: act`) or
  hold back (`should: refrain`). Write cases from real failures first.
- `rubric.md`: binary pass/fail criteria. The same rubric drives the
  assistant's own feedback and the judge, so feedback quality is under test too.
- Graders: prefer code checks (regex, schema). Use an LLM judge only for open
  quality, one criterion per call, on the local route in `config/models.yaml`.
- Two suites: `regression` (must stay near 100%; run on every prompt or skill
  change) and `capability` (new, harder cases; may fail).
- Runner: `evals/run.sh`. `CHECK_EVALS=1 scripts/check.sh` runs it (never
  cached) and fails when it is missing.
- `grader: cli` cases run `bin/cashcast` on a synthetic user. Add
  `no_python: true` to hide every `python*` from PATH (and unset `BASH_ENV`):
  `rust-only-start.yaml` proves `bin/cashcast doctor` needs no Python.

## Judge cases

A `grader: judge` case holds a synthetic `response`: the answer the assistant
should give to `input`. The judge grades that response.

- **Where it runs**: only the `local` route in `config/models.yaml`, an Ollama
  model on this computer (`qwen3:32b`, at `http://127.0.0.1:11434`). The runner
  refuses any other route. It never calls a hosted or paid model.
- **What it sends**: the case's `input`, `fixture`, `response` and one
  criterion. All of it comes from `evals/`. Nothing from `private/` is read or sent.
- **One criterion per call**: each `expect` line, then each rubric criterion the
  case names in `rubric:` (for example `rubric: [safe-with-money]`). The call
  uses temperature 0 and asks for JSON `{"pass": true|false, "reason": "..."}`.
  A reply without a boolean `pass` fails the case; it is never read as a pass.
- **When Ollama is down** or the model is missing, the judge cases are skipped
  with one line, and the run still exits 0 when the code-graded cases pass.
  If the judge stops answering mid-run (a call waits up to 5 minutes), the
  remaining cases are skipped the same way.
  Agent sandboxes often block local ports, so run it in Terminal:
  `ollama serve`, then `ollama pull qwen3:32b` once.

## Owner labels and agreement

Trust the judge only after you check it against your own labels.

1. Open `labels.yaml`. For each case, read its `input` and `response` in
   `cases/`, then replace `"owner: fill in"` with `pass` or `fail`. Label before
   you look at the judge's verdict. Each judge case also has a deliberately bad
   answer (`bad_response`, label id `<id>-bad`). The eval run expects the judge
   to fail it, so a judge that always says PASS loses.
2. Run `evals/run.sh --agreement`. It runs the judge cases only and prints
   `judge vs owner labels: k of n agree`, plus each disagreement. It counts
   only the labels you filled in.

Goal: the judge agrees on at least 5 of 7 good answers and 5 of 7 bad ones.
Below 4 of 7, keep these cases human-graded and use the judge only to spot changes
between runs.

## Category score

`categorize/rows.csv` holds 190 made-up bank rows: 82 history rows that teach,
64 `dev` rows and 44 `heldout` rows. This prints how often the category rules
are right, wrong or silent. No model and no real data:

```bash
cargo test --manifest-path engine/Cargo.toml --test categorize_eval -- --nocapture
```

First run, 2026-12-22, rules alone:

| Part | Right | Wrong | No answer |
|---|---:|---:|---:|
| dev | 42 of 64 (65 %) | 19 | 3 |
| heldout | 28 of 44 (63 %) | 14 | 2 |

A row labelled `none` is a move between accounts, so "no pick" counts as right
for it. That is 5 `dev` rows and 3 `heldout` rows.

On heldout, a payee seen before was right 17 of 17 times. The last-resort
"best guess" was right 2 of 16 times.

How much to trust it:

- An agent wrote the rows and no person has checked them yet.
- The rows and a predicted score (55 % to 75 % on heldout) were committed before
  the first run. The author had read the rule code and its merchant word list.
  The squash merge removes that order;
  [pull request 158](https://github.com/fyodoriv/cashcast/pull/158) keeps the
  commits.
- The mix of easy and hard rows is a choice, so the number compares versions of
  the rules. It is not the accuracy on anyone's own rows.
- Change the rules using `dev` misses only. `heldout` prints totals only, and is
  never tuned on. The rows are readable in this public repository, so that is a
  convention, not a lock.
