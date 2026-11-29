# stablehand

One home for agent engine accounts: how each logs in, where it may run, and
how much of its usage windows is left; and from that, which engine, model
and account the next session starts on.

## A first run

Log at least one engine in by its own login command first: stablehand runs
no login and keeps no secret, it finds bound logins in the engines' homes.
A portable token is added by hand, naming the command that prints it.

```sh
stablehand account scan --add               # add the bound logins in homes on this machine
stablehand account add claude-felix --engine claude-code --token-command 'op read op://Private/claude/token'
stablehand read                             # ask each account's engine for its usage windows
stablehand order set claude-code@opus codex # the order to pick in: engines, and their models
stablehand run claude -p hi                 # start claude on its pick, login handed in
```

## The manual

The engines it knows, a portable login (`stablehand account add --help`),
where it keeps things and every command are in the manual: `stablehand --help`
and `stablehand help all`. The design is in [docs/adr/](docs/adr/); the words
are in [GLOSSARY.md](GLOSSARY.md).

## Install

```sh
brew install sunfmin/tap/stablehand
```

## Working on stablehand

See [CLAUDE.md](CLAUDE.md).
