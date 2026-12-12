# 0008. The usage endpoint's contract is one call an hour

Status: accepted, 2026-12-13 (decided by the worker that split the contract, for Felix)

## Context

claude-code's contract (`truefit.toml`) asked `api.anthropic.com/api/oauth/usage`
three times in a row: a login's windows, a refused bearer (401), a setup
token refused its scope (403). On 2026-12-12 and 2026-12-13 the first got
200 and the next two HTTP 429 `rate_limit_error`. The limit is the host's,
whatever the bearer; measured from this host (JST):

```
06:06:15  stablehand read                      200
06:11     contract, login                      200
06:11     contract, bogus bearer               429, retry-after 2988
06:15:54  bogus bearer                         429, retry-after 2743
07:01:39  stablehand read                      200
07:03:12  contract claude-code (split)         200, passed
07:03:18  bogus bearer                         429, retry-after 3600
```

So a host gets two calls, then up to an hour of 429 (a 429 does not
extend it); stablehand's own reads spend the same allowance. truefit
0.1.48 runs a stand-in's cases back to back, and records a real run only
when every case ran and agreed.

## Decision

- One call of the endpoint per contract: `claude-code` (a login's windows,
  and the unreachable host, which calls nothing), `claude-code-refused`
  (401) and `claude-code-scope` (403), each with its own record.
- Each one's `ready` is `real-curl --ready`: it fails for an hour after
  this host's last contract call of the endpoint, or until a 429's
  retry-after, whichever is later (kept in
  `$XDG_STATE_HOME/stablehand-contract`, response headers only). Runs in a
  row then run one and leave the rest `not run`, never comparing a 429
  with a refusal.
- usage-shape answers `five_hour` and `seven_day` alike as a window the
  reader reads or `null` (unused in its span; the reader skips it), and
  says whether the reader finds any window, which it fails on.

Considered: real-curl sleeping past retry-after (a run of two hours, past
`truefit next`'s `real_limit`); a stand-in answering 429 (unlimited, those
bearers get 401 and 403); a normalise rule over the windows.

## Consequences

- The three records are refreshed by runs an hour apart.
- A read of stablehand's just before a run can still get it a 429, which
  differs; the ready then holds the next try off until the retry-after.
