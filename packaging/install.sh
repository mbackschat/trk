#!/bin/sh
# Installs or updates trk for the person who runs it, and checks everything before it replaces anything (PK-05).
# Usage: install.sh [--version 0.1.0] [--from FOLDER] [--to ~/.local]
set -eu

# In one piece, so that a download that breaks off runs nothing.
main() {
    # Plain addresses and not the interface of GitHub, which needs a login or is closed in some sandboxes for agents.
    releases=https://github.com/mbackschat/trk/releases
    version='' from='' to="$HOME/.local"
    while [ $# -gt 0 ]; do
        case $1 in
            --version) version=${2#v} ;;
            --from) from=$2 ;;
            --to) to=$2 ;;
            *) stop "unknown option $1. Valid: --version, --from, --to" ;;
        esac
        shift 2
    done
    case "$(uname -s) $(uname -m)" in
        'Darwin arm64') target=aarch64-apple-darwin ;;
        'Linux x86_64') target=x86_64-unknown-linux-musl ;;
        'Linux aarch64') target=aarch64-unknown-linux-musl ;;
        *) stop "there is no trk for $(uname -s) $(uname -m)" ;;
    esac
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    trap 'exit 1' HUP INT TERM
    place=$releases/latest/download
    [ -z "$version" ] || place=$releases/download/v$version
    [ -z "$from" ] || place=$from
    fetch SHA256SUMS || stop "there is no release at $place"
    # The list names the version, so that the newest one is found without asking for it.
    archive=$(sed -n "s/^[0-9a-f]\{64\}  \(trk-${version:-[^ ]*}-$target\.tar\.gz\)\$/\1/p" "$work/SHA256SUMS")
    case $archive in
        '' | *[!A-Za-z0-9._-]*) stop "there is no archive for $target at $place, or more than one" ;;
    esac
    fetch "$archive" || stop "there is no archive $archive at $place"
    grep -qx "$(digest "$work/$archive")  $archive" "$work/SHA256SUMS" || stop "the checksum of $archive is not the one in SHA256SUMS"
    top=${archive%.tar.gz}
    tar -xzf "$work/$archive" -C "$work"
    named=${top#trk-} && named="trk ${named%"-$target"}"
    [ "$("$work/$top/bin/trk" --version 2>/dev/null || :)" = "$named" ] || stop "the program in $archive does not run here as $named"

    before=$("$to/bin/trk" --version 2>/dev/null || :)
    if [ -n "$before" ] && [ "$(digest "$work/$top/bin/trk")" = "$(digest "$to/bin/trk")" ]; then
        echo "$named is up to date"
    else
        mkdir -p "$to/bin" "$to/share/man/man1" "$to/share/doc/trk"
        rm -f "$to/share/man/man1/trk.1" "$to/share/man/man1"/trk-*.1
        cp "$work/$top"/share/man/man1/*.1 "$to/share/man/man1/"
        cp "$work/$top"/share/doc/trk/* "$to/share/doc/trk/"
        # Exchanged in one step, so that an agent in the middle of its work finds the old or the new one.
        cp "$work/$top/bin/trk" "$to/bin/.trk.$$"
        chmod 755 "$to/bin/.trk.$$"
        mv -f "$to/bin/.trk.$$" "$to/bin/trk"
        echo "$named is installed in $to/bin${before:+ (before: $before)}"
    fi
    runs=$(command -v trk || :)
    if [ -z "$runs" ]; then
        echo "$to/bin is not on your PATH. Add it to the profile of your shell: export PATH=\"$to/bin:\$PATH\""
    elif [ "$(folder "$runs")" != "$(folder "$to/bin/trk")" ]; then
        echo "Another trk comes first on your PATH: $runs. Remove it, or put $to/bin before it"
    fi
}

# Brings one file of the release into the work folder.
fetch() {
    if [ -n "$from" ]; then
        cp "$from/$1" "$work/$1" 2>/dev/null
    elif command -v curl >/dev/null; then
        curl -fsSL -o "$work/$1" "$place/$1"
    elif command -v wget >/dev/null; then
        wget -q -O "$work/$1" "$place/$1"
    else
        stop "neither curl nor wget is here"
    fi
}

digest() {
    if command -v sha256sum >/dev/null; then sum=$(sha256sum < "$1"); else sum=$(shasum -a 256 < "$1"); fi
    echo "${sum%% *}"
}

# The real folder of a file, because one folder can have two names on the path.
folder() {
    (cd "$(dirname "$1")" 2>/dev/null && pwd -P) || :
}

stop() {
    echo "error: $1. Nothing was changed" >&2
    exit 1
}

main "$@"
