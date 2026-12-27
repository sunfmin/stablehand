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
require_version() {
    said=$("$1" --version 2>&1) || said="no $1: $said"
    has=$(printf '%s\n' "$said" | sed -nE "s/^$1 ([0-9]+\.[0-9]+\.[0-9]+).*/\1/p")
    if [ "$(printf '%s\n' "$2" "$has" | sort -t. -k1,1n -k2,2n -k3,3n | sed -n 1p)" != "$2" ]; then
        echo "gate: \`$1 check\` needs $1 $2 or newer, got '$said'. Run brew upgrade sunfmin/tap/$1 (or brew install sunfmin/tap/$1)." >&2
        exit 1
    fi
}
# Check the development build, then the tagged build and its formula.
DIST=target/release-dry packaging/release.sh dry >/dev/null
require_version sendoff 0.1.0
sendoff check
# Each engine's stand-in answers its cases and each promise has its check.
require_version truefit 0.1.44
truefit check >/dev/null || truefit check
# Each document in its one home, within its budget, against .docfit/baseline.json.
docfit check >/dev/null || docfit check
