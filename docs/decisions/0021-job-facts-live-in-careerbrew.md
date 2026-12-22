# 21. Job facts live in careerbrew

- **Status**: accepted

## Context

`jobs compare` needs pay, hiring and work permit facts. careerbrew already
collects them for the job hunt. A second copy in cashcast would go stale and
would give two answers to one question.

## Decision

- **careerbrew owns** pay rows, postings, hiring facts and work permit rules,
  public and private.
- **cashcast owns** money facts: tax tables, price and rent ratios by city
  (`knowledge/data/city_costs.toml`) and the person's own job (`[job]` and
  `income.employment` in `profile.toml`).
- **One contract**: `careerbrew jobs market --json --show`, schema
  `careerbrew.jobs-market/1`. The row fields are in careerbrew's
  [docs/cashcast.md](https://github.com/fyodoriv/careerbrew/blob/main/docs/cashcast.md).
  cashcast passes no filters and nothing about the person; `--show` asks for the
  person's private rows too, for the report behind the consent gate.
- **No copies**: a test fails when a job table appears under `knowledge/`.
- **Each app works alone**: without careerbrew, `jobs compare --pay N --city C`
  compares one offer.

## Consequences

- A schema change needs a new version and a change in both repos.
- Rows marked `private` reach only the report behind the consent gate, and are
  never the other side of a comparison. The report shows their pay, city, role
  and level, and calls them `yours-1`, `yours-2` in careerbrew's order. It never
  prints their company, notes, source or id, which can name an employer.
  A private permit note is mentioned, never quoted.
