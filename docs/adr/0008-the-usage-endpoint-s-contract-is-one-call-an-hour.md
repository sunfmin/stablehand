# 0008. The usage endpoint's contract is one call an hour

Status: accepted, 2026-12-13 (stablehand#228, decided by its worker for Felix)

## Context

claude-code's reader asks `GET api.anthropic.com/api/oauth/usage`; its
contract (`truefit.toml`, standin `claude-code`) asked it three times in a
row: a login's windows, a refused bearer (401), a setup token refused its
scope (403). On 2026-12-12 and 2026-12-13 06:11 JST the first call got 200
and the next two HTTP 429 `rate_limit_error`, so the run failed although
the stand-in was right.

The limit is the host's, not the bearer's: measured from this host,

```
06:06:15  stablehand read (claude-code account)     200
06:11     contract: a-login-s-windows (login)       200
06:11     contract: a-refused-bearer (bogus bearer)  429, retry-after 2988
06:11     contract: setup token                      429
06:15:54  bogus bearer `sk-ant-oat01-not-a-token`    429, retry-after 2743
```

Both 429s point at the same moment (about 07:01), so a 429 does not push the
limit further. A recorded 429 earlier (`tests/contract/recorded/
claude-code-usage-429.http`) said retry-after 3544. So the endpoint answers
a host a call or two, then holds it off for up to an hour; stablehand's
own reads on the host (each account at most once an hour, `READ_AGAIN`)
spend the same allowance.

truefit (0.1.48, `truefit contract --help`) runs a stand-in's cases in a
row with no wait between them; a case whose `ready` fails makes the whole
real run `not run`; a real run of some cases only records nothing.

## Decision

- One call of the endpoint per contract: the stand-in is split in three,
  `claude-code` (a login's windows, and the unreachable host, which calls
  nothing), `claude-code-refused` (401) and `claude-code-scope` (403), each
  with its own record in `.truefit/`.
- Each one's `ready` is `real-curl --ready`: it fails for an hour after the
  last call any of them made from this host, or until a 429's retry-after
  has passed, whichever is later. `real-curl` keeps when it called and the
  answer's headers in `$XDG_STATE_HOME/stablehand-contract` (no token is in
  them). So three runs in a row run one and leave the others `not run`,
  with when they are ready, instead of comparing a 429 with a refusal.
- usage-shape answers `five_hour` and `seven_day` alike whether they are a
  window the reader reads or `null` (a window not used in its span: the
  reader skips it), and says whether the reader finds any window at all,
  which is what it fails on.

Considered: sleeping past retry-after inside `real-curl` and retrying (one
run would take two hours, past `real_limit` for `truefit next`, and still
loses to a read of stablehand's in between); a stand-in answering 429 (the
refused bearers are answered 401 and 403 when the host is not limited, so
it would be wrong); a normalise rule over the windows (it would hide what
the reader reads).

## Consequences

- Refreshing the three records takes three runs an hour apart; `truefit
  next` offers each as its own stale contract.
- A read of stablehand's on this host just before a run can still get it a
  429, which then differs: the ready holds the next try off until the
  retry-after, and the run is made again after it.
