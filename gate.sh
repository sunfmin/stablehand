#!/bin/sh
# The gate: what must pass before anything lands.
set -e
cd "$(dirname "$0")"
cargo fmt --all --check
# Flux, first and alone: every function of every pure crate checked, none
# trusted or ignored (verify.sh's own comment says how).
./verify.sh --gate
cargo clippy --workspace --all-targets --quiet -- -D warnings
# The tests, measured against .slimfit/baseline.json.
slimfit check
# The release build: both arches, universal, the formula.
DIST=target/release-dry packaging/release.sh dry >/dev/null
# truefit's one step: each engine's stand-in answers every case of its
# contract and each promise is kept (truefit.toml); the real engines' side
# runs outside the gate (`truefit contract --real`). `check` came in 0.1.44.
truefit_min=0.1.44
truefit_has=$(truefit --version | sed -n 's/^truefit \([0-9.]*\).*/\1/p')
if [ "$(printf '%s\n%s\n' "$truefit_min" "$truefit_has" | sort -t. -k1,1n -k2,2n -k3,3n | head -n1)" != "$truefit_min" ]; then
    echo "gate: truefit ${truefit_has:-?} is older than $truefit_min, the first with \`truefit check\`. Upgrade it: brew upgrade sunfmin/tap/truefit" >&2
    exit 1
fi
truefit check >/dev/null || truefit check
# Each document in its one home, within its budget, against .docfit/baseline.json.
docfit check >/dev/null || docfit check
