# 0006. Portable accounts are added by hand; scan finds only bound logins

Status: accepted, 2026-11-29 (Felix, control session: "以后全部用手动添加",
from now on every portable account is added by hand; and
"扫描后目录自动登录的逻辑留着", keep scanning homes for the logins in them)

## Context

`stablehand account scan` found logins two ways: bound ones, an engine's
login file in its default home under `$HOME` or in a `--path`; and portable
ones, each `agent-account-*` entry `optokens list` named with an engine's
token field, whose `optokens get` it took for the account's token command.
The second tied the register to one secret store's naming: when the two
`agent-account-claude-*` entries were deleted from optokens (their tokens
kept under other names), what scan would add no longer matched the register.

## Decision

- scan finds only bound logins in homes, as before, and reads no secret
  store: it runs no `optokens`, and answers no tokens.
- A portable account enters the register only by `stablehand account add
  <name> --engine <engine> --token-command <cmd>`, the person naming where
  its token is kept.
- A portable claude-code token's identity, its organization's hash, is read
  by `account add`, and by `account edit` of a login given or changed: its
  command run once, its organization asked as scan asked it. So a token of
  a bound login's personal organization is still a copy of that account.

## Consequences

- A new portable token is not registered until a person adds it; a token
  moved to another entry is changed by `account edit --token-command`.
- Adding a portable claude-code account runs its token command and one
  request that spends nothing; where either fails, it is added all the
  same, its identity unknown and said why (`identity_unknown`).
