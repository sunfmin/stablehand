# 0009. A managed conversation changes accounts between turns

Status: accepted, 2026-12-23

## Context

A pick handles a new session. A person already working in a conversation
wants the next available account to take over when the engine runs out of
quota, without signing out or choosing a conversation from a list.

## Decision

For Codex and agy, a person can ask stablehand to launch the engine's
official sign-in in a named home. This extends the login decision in
[0001](0001-one-home-for-agent-accounts.md). Each engine owns the only
copy of its credentials and refreshes them in place. Only an explicitly
named group shares conversation data and settings within one engine.

A managed session owns the terminal and runs a child per turn. It reads
the engine's structured events and waits for the child to exit. An explicit
quota failure can hand off the saved conversation by its exact ID. The
register tracks the parent so a switch queued during a turn survives the
child's exit. Ordinary runs retain the native terminal behavior described
in [0002](0002-run-starts-the-engine-on-the-pick.md).

## Consequences

A pinned account requires a person's choice before another account can
continue. In automatic mode a pick stays within the group. A known reset
permits a new quota check. Uncertain tool completion, an ambiguous error
or a missing conversation ID stops the handoff. Continuing from the
engine's saved state cannot guarantee exactly-once execution by the model.
