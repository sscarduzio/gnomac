#!/bin/bash
# Prints a version's section of CHANGELOG.md, without its heading: the text of its GitHub release. Default: the version in Cargo.toml.
# Fails when there is no such section or it is empty. CI runs it, so a version can't be released without its notes.
set -euo pipefail
cd "$(dirname "$0")/.."
V=${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
N=$(awk -v v="$V" '/^## / { on = ($2 == v); next } on' CHANGELOG.md)
[[ $N =~ [^[:space:]] ]] || { echo "CHANGELOG.md has no notes for $V: add a \"## $V - <date>\" section" >&2; exit 1; }
sed '/./,$!d' <<<"$N"
