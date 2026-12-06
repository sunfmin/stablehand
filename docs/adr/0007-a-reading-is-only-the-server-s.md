# 0007. A reading is only the engine's server's; the status line books nothing

Status: accepted, 2026-12-06 (Felix, control-center session: "我觉得这个量只从服务端读取了。",
I think this amount should be read only from the server; the tech lead agreed)

## Context

`stablehand statusline` booked the `rate_limits` Claude Code gives its
status line command as a reading "now". Those numbers are the session's
last API answer's, and an idle session's bar repeats them for hours.

On 2026-12-06 a pick started a session on `claude-nate-ultra` at 12:02:14Z,
and its first turn answered `You've hit your weekly limit`. Its books, the
seven_day window's `resets_at` the same in every row:

```
12:04:04Z  read: five_hour 0, seven_day 100   reader, after the start
12:00:09Z  read: seven_day 89                 status line, stale
11:35:05Z  read: five_hour 0, seven_day 100   reader, true
earlier    read: seven_day 83 / 89, in turns  status line, stale
```

Two idle sessions on that account held 83 and 89. Each refresh differed
from the last entry, so it was booked, and the books took the newest
reading as the truth. In the 24 hours before, 56 of `claude-nate-ultra`'s
69 readings had no `five_hour` window, the status line's shape; for
`claude-code-2`, 106 of 106.

## Decision

- A reading is only what the engine's server answers, through its reader
  (`stablehand read`: the usage endpoint, else the question of ADR 0004).
- The status line books nothing. Its line is the books' latest, as
  `stablehand status` has them. So the books stay fresh where sessions
  run, it starts its detached `stablehand read --now` whenever the account
  has no reading or try in the last ten minutes, whatever its stdin gives.

Considered: keeping the status line as a source, guarded so that within
one window and reset use only goes up. Its numbers carry no time of their
own: a second source of unknown age needs a guard just to be trusted, and
with one source the fact has one home.

## Consequences

- Reads cost little: the question about 3 s and under $0.0002 (ADR 0004),
  the usage endpoint nothing. A portable token is asked at most about 6
  times an hour across all its bars (`reading-<account>.lock`).
- A working session's bar shows the books, up to ten minutes old, not its
  own last answer.
