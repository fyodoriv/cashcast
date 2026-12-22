---
name: job-compare
description: Researches and compares what a person would save per year in one job or another, in two cities or countries (for example an AI engineer in Toronto and in San Francisco, or a job offer against the current job). Reads pay, demand and work-permit facts from careerbrew, adds tax, rent and prices, and gives a range, the break-even pay and what blocks the move. Use when the user asks "how much would I save if I move to X", "compare this job with that one", "is this offer better than my job", or names a new role or city to compare. Don't use for pay or demand alone (use careerbrew's careerbrew-job-market), to compare Canadian cities on one fixed salary (use the Relocation view), or to search for openings.
---

# Compare a job in two cities

The answer is yearly savings: pay, less tax, less living costs. Pay alone misleads.

Two apps answer this together, and each fact has one owner:

| careerbrew owns | cashcast owns |
|---|---|
| Pay, postings, hiring demand, work permits, offers | Tax, rent, prices, the person's own job and budget, savings, break-even pay |

`bin/cashcast jobs compare` reads the job facts by running careerbrew itself. The
person's own offers in careerbrew reach only that report, behind the consent gate.
Never run `careerbrew jobs market --show` yourself.
Never copy a pay row into cashcast, and never redo the tax by hand or in a new script.

## Steps

1. **Fix the role in one line.** "Web developer", "AI engineer" and "all software
   jobs" have different pay in the same city. Never use one role's pay for another.
2. **Read the job facts.** Run `careerbrew jobs market --role <role>`. When a role,
   level or city is missing or stale, follow careerbrew's `careerbrew-job-market`
   skill to research and store it there. Then come back.
3. **Check the money facts.** A new city needs a sourced `[[cities]]` row in
   `knowledge/data/city_costs.toml`. A new country also needs a tax model in the
   engine: if it has none, stop there and say so. Then run
   `bin/cashcast knowledge check`.
4. **Compare.** Run `bin/cashcast jobs compare --role <role>`. If the report is
   withheld, give the person the `consent grant` command it prints. Try the
   inputs that could flip the result: `--rent-away` (a smaller home),
   `--fx`, `--filing joint`.
   - **Run it at the planned budget and at the real spending.** Pass `--spending`
     with the last 12 months' monthly average, from `bin/cashcast spending`. Never
     use the planned figure as the real one. With less than 12 months of data, say
     so. When the two differ, the first lines of the answer name the budget they
     use and give both results.
   - **One offer, or no careerbrew:** `bin/cashcast jobs compare --pay <amount>
     --city <city>`, with `--salary-only` when the amount leaves out stock.
   - Without careerbrew, say that market pay is missing. Never guess it.
5. **Check the block.** Can the person legally work there? Use the permit facts
   in the report, then the live official page. For citizenship dates use
   `bin/cashcast citizenship`. Never assume a visa.
6. **Answer.** Follow "The answer" below. Save it with "Private side".

## The answer

1. First lines: who saves more, by how much, as a range. When the range crosses
   zero, say it can go either way and give the break-even pay. Never name a winner.
2. One table, both currencies: pay, tax, living costs, saved, compared with home.
   Compare like with like: salary with salary, total pay with total pay, and the
   same company in both cities first.
3. What flips the result, then what blocks the move.
4. Warnings where they apply: startup stock may never be sellable; self-reported
   pay; few reports; one source; a model instead of a real pay stub.
   Use pay with stock only from a source you read, never from a search summary.
   Levels.fyi has its own rule in careerbrew's `careerbrew-job-market` skill.
   With no such source, leave it out and give the break-even pay instead.
5. What is not counted: moving costs, stock lost on leaving, tax on leaving the
   country, children.
6. One source link per main claim. Quote forum comments as opinions, with the year.

## Private side

The repo is public. Never put the person's pay, rent, employer, plans or results
in the repo, a task, a commit or a pull request.

- Their own job: the `[job]` table in their `profile.toml`, with the take-home
  pay from a pay stub. The command uses it instead of the tax model. When that
  figure counts stock, set `pay` there to total pay, or the tax column is wrong.
- A real offer, or Levels.fyi figures: careerbrew's private `jobs/market.yaml`
  (`careerbrew data edit jobs/market.yaml`), never in either repo. The report
  calls these rows `yours-1`, `yours-2` in careerbrew's order and hides the company name.
- The written answer: their private `reports/` folder, named
  `jobs-<role>-<city>-<date>.md`. Read the newest one before you start again.
- Moving is a question, not a decision. Never apply, message a recruiter or give
  notice for the person.
