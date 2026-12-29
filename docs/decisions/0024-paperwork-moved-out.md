# 24. Paperwork moved to a separate app

Date: 2026-12-29 · Status: accepted · Supersedes: [decision 0017](0017-paperwork-local-encrypted.md)

## Context

cashcast is a financial assistant. Paperwork (citizenship steps, the presence count,
the guided application and test practice) is not a money task. The owner moved it to
a separate app.

## Decision

- cashcast removes the `paperwork` and `citizenship` commands, the Citizenship test
  view, their skills, docs, tests and evals.
- The engine drops `aes-gcm` and `getrandom`.
- The privacy guards for `private/**/paperwork` and `.sqv` files stay.

## Consequences

- Sealed files stay in the user's `private/users/<name>/paperwork/` folder until the
  owner moves them. cashcast deletes and migrates nothing.
- cashcast must keep never reading them, and agents never open that folder.
- The key stays in the macOS Keychain (service `cashcast`, account `paperwork-key`).
  Do not delete it while sealed files need it.
