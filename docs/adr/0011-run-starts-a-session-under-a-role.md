# 0011. `stablehand run --role` starts a session under a rolesmith role

Status: accepted, 2026-12-28 (Felix: 「stablehand的那个也加吧。」)

## Context

A person wants a tech lead in whatever directory they are in, by one short
line. rolesmith keeps what a role says and starts no engine; each engine
takes instructions its own way; and which engine a session starts on is
known after stablehand's pick.

## Decision

- `stablehand run --role <role>` adds the text `rolesmith prompt <role>`
  prints to the session's instructions. The role's content is rolesmith's;
  how each engine is given it is stablehand's, beside its model flag.
- claude-code and pi take it by `--append-system-prompt`, grok by `--rules`,
  codex by `-c developer_instructions=…`. Tried 2026-12-28 on claude-code,
  codex and grok: each named itself the role. pi's is read from its help.
- agy, kimi and dsh have no such flag. A walk of the order passes them
  over; naming one is refused. Sending the text as a first message was
  rejected: it starts a turn nobody asked for.

## Consequences

- `--role` needs rolesmith on PATH; nothing else of stablehand does.
- ringmaster's own `--role` does not use this: its workers read a role's
  files, installed per worker, on any engine, with or without stablehand.
