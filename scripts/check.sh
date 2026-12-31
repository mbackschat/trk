#!/bin/sh
# Runs all checks and keeps the build folder small. Usage: scripts/check.sh [[commit] test filter...]
# With filters it runs only the matching tests. With commit before them, also everything that takes seconds.
set -eu
cd "$(dirname "$0")/.."

# Cargo never removes outdated builds of our own code. The build for cargo install does not count.
# The limit leaves room for several rounds: a complete build with tests and linter needs over 1,500 MB (2026-12-30), and with that as the
# limit every check deleted our own build and compiled it again.
limit_mb=3000
tidy() {
    # Throwaway copies and their builds belong here, so that nobody has to remember to delete them.
    rm -rf target/scratch
    size=$(du -sm target/debug 2>/dev/null | cut -f1)
    [ "${size:-0}" -le "$limit_mb" ] && return
    # Our own code first: dependencies take most of the time to build again.
    cargo clean --quiet --profile dev --package trk
    size=$(du -sm target/debug | cut -f1)
    [ "$size" -le "$limit_mb" ] || cargo clean --quiet --profile dev
    echo "build folder was over $limit_mb MB and has been cleaned"
}
trap tidy EXIT

# The machine belongs to the person working on it, so builds and tests leave most of it free.
export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2

# The tests start thousands of git processes on repositories that live for seconds. Those need neither to survive a power failure nor
# to be tidied up, and on macOS not the launcher /usr/bin/git, which costs as much again as a small git command (2026-12-29).
mkdir -p target/tools
export GIT_CONFIG_GLOBAL="$PWD/target/tools/gitconfig"
# A file, because git does not hand settings from the environment to the receiving side of a push.
printf '[include]\n\tpath = ~/.gitconfig\n[core]\n\tfsync = none\n[gc]\n\tauto = 0\n[maintenance]\n\tauto = false\n[receive]\n\tautogc = false\n' > "$GIT_CONFIG_GLOBAL"
# No test may ever reach a real host, not even by mistake: hundreds of pushes look like abuse.
printf '[url "file:///tests-never-use-a-real-host/"]\n\tinsteadOf = https://github.com/\n\tinsteadOf = git@github.com:\n\tinsteadOf = ssh://git@github.com/\n' >> "$GIT_CONFIG_GLOBAL"
if [ "$(command -v git)" = /usr/bin/git ] && real=$(xcrun -f git 2>/dev/null) && [ "$real" != /usr/bin/git ]; then
    ln -sf "$real" target/tools/git
    PATH="$PWD/target/tools:$PATH"
fi

quick() {
    cargo fmt --check
    nice -n 10 python3 -B scripts/test_agent_tools.py
    nice -n 10 python3 -B scripts/test_proposals.py
    nice -n 10 python3 -B -m unittest discover -s packaging
    nice -n 10 cargo clippy --locked --quiet --all-targets -- -D warnings
    nice -n 10 cargo build --locked --quiet
    nice -n 10 python3 -B scripts/test_manuals.py target/debug/trk
}

if [ "${1:-}" = commit ]; then
    shift
    [ $# -gt 0 ] || { echo "name the affected tests: scripts/check.sh commit FILTER..." >&2; exit 2; }
    quick
    # All unit tests, because they take less than a second and a filter for the suite skips them.
    nice -n 10 cargo test --locked --quiet --lib
    nice -n 10 cargo test --locked --quiet --test suite -- "$@"
    exit
fi
if [ $# -gt 0 ]; then
    nice -n 10 cargo test --locked --quiet --lib --test suite -- "$@"
    exit
fi
# What takes seconds comes before the long tests, so that a small slip does not cost a whole run.
quick
nice -n 10 cargo test --locked --quiet
nice -n 10 python3 -B scripts/test_walkthrough.py
scripts/walkthrough.sh
