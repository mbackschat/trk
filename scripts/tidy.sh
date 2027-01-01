#!/bin/sh
# Keeps the build folder small, because Cargo never removes outdated builds. scripts/check.sh runs it at its end. Usage: tidy.sh [TARGET]
set -eu
target=${1:-target}
size() { [ ! -d "$1" ] || du -sm "$1" | cut -f1; }

# Throwaway copies and their builds belong here, so that nobody has to remember to delete them.
rm -rf "$target/scratch"
# Builds of a release. They are packed into dist/ directly after they were made, and each target takes 400 MB and more.
rm -rf "$target"/*-apple-darwin "$target"/*-linux-musl

# Our own code first: dependencies take most of the time to build again.
shrink() {
    folder=$1 limit=$2 profile=$3
    [ "$(size "$folder" | grep . || echo 0)" -gt "$limit" ] || return 0
    cargo clean --quiet --target-dir "$target" --profile "$profile" --package trk
    [ "$(size "$folder" | grep . || echo 0)" -le "$limit" ] || cargo clean --quiet --target-dir "$target" --profile "$profile"
    echo "$folder was over $limit MB and has been cleaned"
}
# The limit leaves room for several rounds: a complete build with tests and linter needs up to 2,600 MB (2027-01-01), and with that as the
# limit nearly every check deleted our own build and compiled it again. Both limits together keep the folder below 5 GB.
shrink "$target/debug" 4000 dev
# From cargo install, which leaves about 45 MB of each version behind. One round needs 470 MB (2026-12-31).
shrink "$target/release" 800 release
