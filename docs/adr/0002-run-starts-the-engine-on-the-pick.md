# 0002. `stablehand run` starts the engine on the pick, and counts its sessions

Status: accepted, 2026-11-24 (Felix, control session; in 0a90b5b)

## Context

A pick (0001) answers an engine, a model and an account; credential answers
the login. A person, a script or factorium then had to put both together
into the engine's command, its environment and home, by hand, every time.
And `pick --running` was the caller's count alone, so a session a person
started by hand was counted by nobody.

## Decision

- `stablehand run` picks and starts the command on the pick; the login
  reaches the child in its environment alone, never on a command line.
- run waits for the child, no exec: the terminal is shared, its exit status
  is stablehand's, and a signal another process sends stablehand is
  forwarded. One the kernel sends (^C, a hangup) is not: it already reached
  the child's process group.
- While the child runs its session is a row of the register, which pick
  counts beside `--running`, so a session run started is counted by every
  caller.
- `run --home` is refused for a bound claude-code account: its session runs
  in the account's own home. A portable one (`claude setup-token`) needs no
  login file and takes `--home`.

## Why `--home` is refused for a bound claude-code account

Found on this host (2026-11-24, Claude Code 2.1.331, macOS 27.2) from the
installed binary's JavaScript and the host's state, with no login or
refresh forced: a refresh on a linked copy would have spent the person's
own refresh token.

- Claude Code reads a linked login file: with its config dir holding a link
  to `~/.claude/.credentials.json`, `claude auth status` answers logged in.
- It writes a refreshed login by renaming a new file over the path, opened
  with `O_NOFOLLOW`: the link becomes a copy, and the linked file keeps the
  old, spent refresh token. Two copies of one refresh token log each other
  out.
- It writes a login to the Keychain first and to the file only when that
  fails, as it does in an ssh or agent session (the login keychain locked).

## Consequences

- A bound claude-code account logged in only at the desktop (its login in
  the Keychain) is not logged in to stablehand, whose test is the file.
  Logging it in from an agent's session writes the file.
- A session started other than by run is counted only by `--running`.
