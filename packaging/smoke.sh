#!/bin/sh
# Installs a published release as a user would and works with it (PK-05). For a fresh machine or container: it adds packages and installs
# into /usr/local. With --here it leaves the machine alone and needs a folder: smoke.sh VERSION --here FOLDER [options of install.sh]
# With --npm it installs the npm package instead, offline and as whoever runs it: smoke.sh VERSION --npm PACKAGE FOLDER
set -eu
version=${1#v}
shift
to=/usr/local
npm=''
if [ "${1:-}" = --npm ]; then
    npm=$2
    to=$3
elif [ "${1:-}" = --here ]; then
    to=$2
    shift 2
elif command -v apt-get >/dev/null; then
    apt-get update -qq && apt-get install -qqy --no-install-recommends ca-certificates curl git >/dev/null
elif command -v dnf >/dev/null; then
    dnf install -qy git
elif command -v apk >/dev/null; then
    # Alpine has wget and no curl.
    apk add -q git
fi
if [ -n "$npm" ]; then
    npm install --global --offline --ignore-scripts --no-audit --no-fund --prefix "$to" "$npm"
else
    script=$(dirname "$0")/install.sh
    sh "$script" --version "$version" --to "$to" "$@"
    sh "$script" --version "$version" --to "$to" "$@" | grep -x "trk $version is up to date"
fi
PATH=$to/bin:$PATH
[ "$(trk --version)" = "trk $version" ]
[ -s "$to/share/man/man1/trk.1" ]
[ -n "$npm" ] || [ -s "$to/share/doc/trk/LICENSE" ]

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work/home" XDG_DATA_HOME="$work/data" TRK_MEMBER=anna
mkdir "$HOME"
git config --global user.name anna && git config --global user.email anna@example.invalid && git config --global init.defaultBranch main
handover() {
    trk new "Refund currency" --criterion "Receipt shows EUR" --state todo
    trk next 1
    trk finish 1 "Checked EUR" --met 1
    trk ls --state review | grep "PAY-1 Review"
}
mkdir "$work/alone" && cd "$work/alone"
trk init alone --key PAY --backend sqlite
handover
# A tracker in Git, with a shared repository beside it instead of a host.
git init -q --bare "$work/shared.git" && git init -q "$work/team" && cd "$work/team"
git remote add origin "$work/shared.git" && git commit -q --allow-empty -m "chore: begin" && git push -q origin main
trk init team --key PAY --remote origin
handover
git -C "$work/shared.git" rev-parse -q --verify refs/heads/trk >/dev/null
echo "trk $version works on $(uname -s) $(uname -m), $(git --version)"
