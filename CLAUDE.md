# stablehand

One home for agent engine accounts: their logins and their usage windows.
See `README.md`; the words are in `GLOSSARY.md`, the decisions in `docs/adr/`.

One agent directs the work with `ringmaster` in one directory on one branch.
The director runs `./gate.sh` once and pushes the default branch when it
passes. Keep unfinished work in GitHub issues.

Only when the owner asks for a release, run `sendoff plan stablehand`.
Review the plan, then run `sendoff run <plan id>` (ADR 0010).

Follow `slimfit next`. When Slimfit needs a mutants record, the director
uses `ringmaster start` to give a second agent the diff and the output of
`slimfit check --mutants`. That agent picks the mutants (`slimfit help picker`).
Run the picks at background priority and record the result with
`slimfit record-mutants`.

The gate checks formatting, Flux (`./verify.sh --gate`), clippy, tests
(`slimfit check`), the development build (`packaging/release.sh dry`),
the release build (`sendoff check`), `truefit check` and `docfit check`.
What is decided with no I/O lives in a pure crate under `crates/`. Flux
proves every function with none trusted or ignored (`agent-cli help flux`).
Test each engine reader through a stand-in declared in `truefit.toml`.
Run `truefit contract --real <engine>` outside the gate and commit the date in
`.truefit/`.

Never print, log or commit a token, a refresh token or an account's email:
tests use stand-ins, and a real run's evidence is the response's shape.

The manual (`stablehand --help`) is assembled by agent-help from doc comments
on what each fact belongs to; no help is written anywhere else, and the test
`the_manual_is_whole` checks it.
