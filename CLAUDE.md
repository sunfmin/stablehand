# stablehand

One home for agent engine accounts: their logins and their usage windows.
See `README.md`; the words are in `GLOSSARY.md`, the decisions in `docs/adr/`.

`./gate.sh` (fmt, Flux via `./verify.sh --gate`, clippy, tests via `slimfit
check`, the release dry run, `truefit contract`) must pass before anything
lands. What is decided with no I/O lives in a pure crate under `crates/`,
every function of it proved by Flux: none trusted or ignored
(`agent-cli help flux`).

Each change follows `slimfit next`'s loop and the rule for its mutants in
`slimfit help factorium` (run `slimfit help` for the rest). Each engine
reader is tested through a stand-in declared in `truefit.toml`, its real side
run with `truefit contract --real <engine>` and the date committed in
`.truefit/`.

Never print, log or commit a token, a refresh token or an account's email:
tests use stand-ins, and a real run's evidence is the response's shape.

The manual (`stablehand --help`) is assembled by agent-help from doc comments
on what each fact belongs to; no help is written anywhere else, and the test
`the_manual_is_whole` checks it.
