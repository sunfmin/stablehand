# stablehand

One home for agent engine accounts: how each logs in, where it may run, and
how much of its usage windows is left; and from that, which engine, model
and account the next session starts on.

## Install

```sh
brew install sunfmin/tap/stablehand
```

## The manual

Everything else, a first run among it, is in the manual: `stablehand --help`,
`stablehand <command> --help` and `stablehand help all`. The design is in
[docs/adr/](docs/adr/); the words are in [GLOSSARY.md](GLOSSARY.md).

## Working on stablehand

See [CLAUDE.md](CLAUDE.md).

Only when the owner asks for a release, run `sendoff plan stablehand`.
Review the version, commits and any refusals, then run `sendoff run <plan id>`
(ADR 0010).
