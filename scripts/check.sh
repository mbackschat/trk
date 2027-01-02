#!/bin/sh
# Runs all checks and keeps the build folder small. Usage: scripts/check.sh [[commit] test filter...]
# With filters it runs only the matching tests. With commit before them, also everything that takes seconds, and the tests that fit the changed
# files, which scripts/affected.py chooses. With waiting alone, the related tests that had no room there. With linux alone, the linter for Linux.
set -eu
cd "$(dirname "$0")/.."

trap scripts/tidy.sh EXIT

# Before the settings below, because what a person has told Git to ignore is no change.
if [ "${1:-}" = commit ]; then
    chosen=$(shift && python3 -B scripts/affected.py "$@")
    # Few enough tests to have four at a time.
    RUST_TEST_THREADS="${RUST_TEST_THREADS:-4}"
fi

# The machine belongs to the person working on it, so builds and tests leave most of it free. The workflow for a release sets more.
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}" RUST_TEST_THREADS="${RUST_TEST_THREADS:-2}"

# The tests start thousands of git processes on repositories that live for seconds. Those need neither to survive a power failure nor
# to be tidied up, and on macOS not the launcher /usr/bin/git, which costs as much again as a small git command (2026-12-29).
mkdir -p target/tools
export GIT_CONFIG_GLOBAL="$PWD/target/tools/gitconfig"
# A file, because git does not hand settings from the environment to the receiving side of a push. Nothing personal is in it: a test that
# needed the name of whoever runs it passed on the Mac and failed on Linux (2026-12-31).
printf '[core]\n\tfsync = none\n[gc]\n\tauto = 0\n[maintenance]\n\tauto = false\n[receive]\n\tautogc = false\n' > "$GIT_CONFIG_GLOBAL"
# No test may ever reach a real host, not even by mistake: hundreds of pushes look like abuse.
printf '[url "file:///tests-never-use-a-real-host/"]\n\tinsteadOf = https://github.com/\n\tinsteadOf = git@github.com:\n\tinsteadOf = ssh://git@github.com/\n' >> "$GIT_CONFIG_GLOBAL"
if [ "$(command -v git)" = /usr/bin/git ] && real=$(xcrun -f git 2>/dev/null) && [ "$real" != /usr/bin/git ]; then
    ln -sf "$real" target/tools/git
    PATH="$PWD/target/tools:$PATH"
fi

quick() {
    cargo fmt --check
    python3 -B scripts/file_sizes.py
    nice -n 10 python3 -B scripts/test_file_sizes.py
    nice -n 10 python3 -B scripts/test_agent_tools.py
    nice -n 10 python3 -B scripts/test_proposals.py
    nice -n 10 python3 -B scripts/test_tidy.py
    nice -n 10 python3 -B scripts/test_affected.py
    nice -n 10 python3 -B -m unittest discover -s packaging
    nice -n 10 cargo clippy --locked --quiet --all-targets -- -D warnings
    nice -n 10 cargo build --locked --quiet
    nice -n 10 python3 -B scripts/test_manuals.py target/debug/trk
}

# The linter for the other system, before a release starts on GitHub. It compiles nothing to run, but SQLite and ring bring C code.
if [ "${1:-}" = linux ]; then
    tool="$PWD/packaging/zig.sh"
    export CC_x86_64_unknown_linux_musl="$tool cc" AR_x86_64_unknown_linux_musl="$tool ar" TRK_ZIG_TARGET=x86_64-linux-musl
    nice -n 10 cargo clippy --locked --quiet --all-targets --target x86_64-unknown-linux-musl -- -D warnings
    echo "nothing to correct for Linux"
    exit
fi

if [ "${1:-}" = waiting ]; then
    chosen=$(python3 -B scripts/affected.py --waiting)
    if [ -z "$chosen" ]; then
        echo "no test waits"
        exit
    fi
    # shellcheck disable=SC2086
    nice -n 10 cargo test --locked --quiet --test suite -- $chosen
    # shellcheck disable=SC2086
    python3 -B scripts/affected.py --ran $chosen
    exit
fi

if [ "${1:-}" = commit ]; then
    shift
    quick
    # All unit tests, because they take less than a second and a filter for the suite skips them.
    nice -n 10 cargo test --locked --quiet --lib
    # Names of tests have no spaces.
    # shellcheck disable=SC2086
    nice -n 10 cargo test --locked --quiet --test suite -- $chosen
    # shellcheck disable=SC2086
    python3 -B scripts/affected.py --ran $chosen
    exit
fi
if [ $# -gt 0 ]; then
    nice -n 10 cargo test --locked --quiet --lib --test suite -- "$@"
    python3 -B scripts/affected.py --ran "$@"
    exit
fi
# What takes seconds comes before the long tests, so that a small slip does not cost a whole run.
quick
nice -n 10 cargo test --locked --quiet
python3 -B scripts/affected.py --ran
nice -n 10 python3 -B scripts/test_walkthrough.py
scripts/walkthrough.sh
