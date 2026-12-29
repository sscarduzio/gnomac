#!/bin/bash
# push.sh: my changes to the libraries as patches, then everything to the branch open-base of sscarduzio/gnomac (never main)
cd "$(dirname "$0")" || exit 1; set -e
[ -z "$(git status --porcelain)" ] || { echo "commit first"; git status --short; exit 1; }
rm -rf patches
for d in libkrun virglrenderer mesa gvproxy; do
    [ -z "$(git -C dep/$d status --porcelain -uno)" ] || { echo "dep/$d: commit first"; exit 1; }
    b=$(git -C dep/$d log -1 --format=%H --author='^((?!Scarduzio).)*$' --perl-regexp)
    mkdir -p patches/$d; echo "$(git -C dep/$d remote get-url origin) $b" > patches/$d/BASE
    git -C dep/$d format-patch -q --zero-commit --no-signature -N -o "$PWD/patches/$d" $b..HEAD
done
for d in $(sed -n 's/^ *for d in \(libkrun.*\); do$/\1/p' setup.sh | head -1); do ls patches/$d/BASE patches/$d/*.patch >/dev/null || { echo "not pushed: setup.sh needs patches/$d"; exit 1; }; done
git add -A patches; git diff --cached --quiet || git commit -qm "Patches for the libraries" -m 'Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>'
! git log -p | grep -E "BEGIN [A-Z ]*PRIVATE KEY|/Users/[a-z]" || { echo "not pushed: a key or a home folder in the history"; exit 1; }
git push -q origin HEAD:refs/heads/open-base; git ls-remote origin refs/heads/open-base
