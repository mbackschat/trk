#!/bin/sh
# The C compiler (cc) and archiver (ar) for Linux on a Mac: zig of a fixed release, from the cache of uv and without an installation.
set -eu
tool=$1
shift
if [ "$tool" = ar ]; then
    exec uvx --quiet --from ziglang==0.17.1 python-zig ar "$@"
fi
for word do
    shift
    # Rust names the target in words that zig does not know, and the caller has named it already.
    case $word in --target=*) ;; *) set -- "$@" "$word" ;; esac
done
# Without the checks for undefined behavior, which zig adds and which need a library of its own.
exec uvx --quiet --from ziglang==0.17.1 python-zig cc -target "$TRK_ZIG_TARGET" -fno-sanitize=all "$@"
