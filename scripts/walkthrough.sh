#!/bin/sh
# Replay the examples. The record argument verifies a complete candidate before applying its diff.
set -eu
command -v python3 >/dev/null || { echo "missing prerequisite: python3" >&2; exit 1; }
exec python3 -B "$(dirname "$0")/walkthrough.py" "$@"
