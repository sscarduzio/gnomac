#!/bin/bash
# passes.sh: passes.c in Linux, three times: several pictures drawn in one go on the Mac's GPU, each must keep its own indices
cd "$(dirname "$0")"; ./ssh.sh 'cat > /tmp/passes.c' < passes.c
./ssh.sh 'gcc -w -O1 -o /tmp/passes /tmp/passes.c -lEGL -lGL || exit 1; set -a; . /etc/environment; export EGL_PLATFORM=surfaceless; bad=0; for i in 1 2 3; do o=$(/tmp/passes 2>/dev/null) || bad=1; echo "$o"; case $o in zink*) ;; *) bad=1;; esac; done; exit $bad'; r=$?; [ $r = 0 ] && echo "passes: ok" || echo "passes: WRONG"; exit $r
