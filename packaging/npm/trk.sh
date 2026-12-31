#!/bin/sh
# npm puts a link to this file on the PATH. The programs are in the package, so nothing is fetched and Node.js is not started.
self=$0
while [ -L "$self" ]; do
    to=$(readlink "$self")
    case $to in
        /*) self=$to ;;
        *) self=${self%/*}/$to ;;
    esac
done
system=$(uname -sm)
case $system in
    'Darwin arm64') target=aarch64-apple-darwin ;;
    'Linux x86_64') target=x86_64-unknown-linux-musl ;;
    'Linux aarch64') target=aarch64-unknown-linux-musl ;;
    *)
        echo "error: there is no trk for $system" >&2
        exit 1
        ;;
esac
exec "${self%/*}/../programs/$target/trk" "$@"
