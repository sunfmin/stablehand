# 0010. sendoff releases stablehand

Status: accepted, 2026-12-28 ("Move this repository's release to `sendoff`.")

## Context

The tap can start a build even if the caller loses the reply. Removing
the tag then can break that build. The tools that share the tap need a
common way to resume an interrupted release.

## Decision

Only when the owner asks for a release, run `sendoff plan stablehand`.
Review the commits, version and any refusals, then run `sendoff run <plan id>`.
Resume with the same id after an interruption.

sendoff checks the planned commit, pushes its tag and watches the tap's
workflow. The tap builds, signs, notarizes and publishes the universal
macOS binary. sendoff verifies the formula, archive and local installation.
A published release keeps its tag.

## Consequences

`packaging/release.sh build vX.Y.Z OUT` stamps the tag version and writes
the binary and formula without editing `Cargo.toml`. The gate runs
`sendoff check` for that build and `packaging/release.sh dry` for the
development version.
