#!/bin/sh
# sendoff and the tap call build with a version tag and an output directory.
# The tap signs the universal binary and fills in the formula.
# The gate also builds the development version with dry in ${DIST:-dist}.
set -eu
cd "$(dirname "$0")/.."

# Leave a cargo already on PATH first until `build` selects the pinned toolchain.
PATH="$PATH:$HOME/.cargo/bin"
export PATH

REPO=https://github.com/sunfmin/stablehand
TARGETS="aarch64-apple-darwin x86_64-apple-darwin"

usage() {
    echo "usage: release.sh build <vX.Y.Z> <outdir> | dry" >&2
    exit 2
}

# toolchain: the toolchain rust-toolchain.toml pins (the one the gate passed)
# with both targets, its own bin first on PATH: a `cargo` ahead of rustup's
# there (Homebrew's) has no Intel target, and rustup's proxy is not enough, as
# the cargo it starts still finds the `rustc` that is first on PATH. Installs
# it and adds a missing target (into ~/.rustup): the tap's runner has neither.
toolchain() {
    command -v rustup >/dev/null || {
        echo "release: building both arches needs rustup (https://rustup.rs)" >&2
        exit 1
    }
    rustup toolchain install --no-self-update >/dev/null
    # shellcheck disable=SC2086 # the targets are words
    rustup target add $TARGETS >/dev/null
    PATH="$(dirname "$(rustup which cargo)"):$PATH"
    export PATH
}

# desc: Cargo.toml's [package] description.
desc() {
    awk '/^\[/ { p = ($0 == "[package]") }
        p && /^description *= *"/ { sub(/^description *= *"/, ""); sub(/"$/, ""); print; exit }' Cargo.toml
}

# check_desc <desc>: fails, naming the rule it breaks, unless the desc is a
# sentence of what the tool does: not empty, at most 80 characters (Homebrew's
# cap), not starting with the tool's name, without implementation words
# (`binary`, `parses a command`), no period at its end, no `"` or `\`.
check_desc() {
    why=
    case "$1" in
    '') why="is empty" ;;
    [Ss]tablehand*) why="starts with the tool's name" ;;
    *binary* | *"parses a command"*) why="says 'binary' or 'parses a command': say what the tool does" ;;
    *.) why="ends with a period" ;;
    *'"'* | *\\*) why="holds a '\"' or a '\\'" ;;
    esac
    [ -n "$why" ] || [ ${#1} -le 80 ] || why="is longer than 80 characters"
    [ -z "$why" ] || {
        echo "release: Cargo.toml's description '$1' $why" >&2
        exit 1
    }
}

# skill_when: the agent skill's description, or nothing when the repo holds no
# skill. It must begin with `Use when` and fit in 150 characters.
skill_when() {
    [ -f skills/stablehand/SKILL.md ] || return 0
    when=$(awk 'NR == 1 && $0 != "---" { exit } NR > 1 && $0 == "---" { exit }
        NR > 1 && sub(/^description: */, "") { print; exit }' skills/stablehand/SKILL.md)
    case "$when" in
    "Use when"*) ;;
    *)
        echo "release: skills/stablehand/SKILL.md's description does not begin with 'Use when': '$when'" >&2
        exit 1
        ;;
    esac
    [ "$(printf '%s' "$when" | LC_ALL=en_US.UTF-8 wc -m)" -le 150 ] || {
        echo "release: skills/stablehand/SKILL.md's description is longer than 150 characters" >&2
        exit 1
    }
    printf '%s\n' "$when"
}

# build <release or empty> <outdir>: the universal binary and the formula in
# <outdir>; answers (in $version) the version the binary says. An empty
# release builds the development form.
build() {
    formula_desc=$(desc)
    check_desc "$formula_desc"
    when=$(skill_when)
    toolchain
    # crates/stablehand-service/build.rs takes a set STABLEHAND_RELEASE, even an empty one, as the version.
    if [ -n "$1" ]; then export STABLEHAND_RELEASE="$1"; else unset STABLEHAND_RELEASE; fi
    slices=
    for target in $TARGETS; do
        cargo build --release --locked --quiet -p stablehand --target "$target"
        slices="$slices target/$target/release/stablehand"
    done
    mkdir -p "$2"
    # shellcheck disable=SC2086 # the slices are paths without spaces
    lipo -create -output "$2/stablehand" $slices
    archs=$(lipo -archs "$2/stablehand")
    [ "$archs" = "x86_64 arm64" ] || {
        echo "release: $2/stablehand holds '$archs', not 'x86_64 arm64'" >&2
        exit 1
    }
    version=$("$2/stablehand" --version | sed 's/^stablehand //')
    [ -z "$1" ] || [ "$version" = "$1" ] || {
        echo "release: $2/stablehand --version says 'stablehand $version', not 'stablehand $1'" >&2
        exit 1
    }
    marker=
    [ -z "$when" ] || marker="  # audience: agent
  # agent-when: $when
"
    cat >"$2/stablehand.rb" <<FORMULA
class Stablehand < Formula
${marker}  desc "$formula_desc"
  homepage "$REPO"
  url "@URL@"
  sha256 "@SHA256@"
  version "$version"

  depends_on :macos

  def install
    bin.install "stablehand"
  end

  test do
    assert_equal "stablehand #{version}", shell_output("#{bin}/stablehand --version").strip
  end
end
FORMULA
    ruby -c "$2/stablehand.rb" >/dev/null
}

case "${1:-}" in
build)
    [ $# -eq 3 ] || usage
    case "$2" in
    v*[!0-9.]* | v*.*.*.*) usage ;;
    v[0-9]*.[0-9]*.[0-9]*) ;;
    *) usage ;;
    esac
    build "${2#v}" "$3"
    echo "release: built stablehand $version, universal, in $3"
    ;;
dry)
    [ $# -eq 1 ] || usage
    DIST=${DIST:-dist}
    build "" "$DIST"
    case "$version" in
    *[!0-9a-z.+]* | *+*+*) dev=no ;;
    [0-9]*.[0-9]*.[0-9]*+[0-9]*.g[0-9a-f]*) dev=yes ;;
    *) dev=no ;;
    esac
    [ "$dev" = yes ] || {
        echo "release: $DIST/stablehand --version says '$version', not X.Y.Z+<commits>.g<commit>[.dirty]" >&2
        exit 1
    }
    echo "release: dry ok (stablehand $version, universal, $DIST)"
    ;;
*) usage ;;
esac
