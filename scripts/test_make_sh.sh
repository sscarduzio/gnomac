#!/bin/bash
# guest/omarchy/make.sh: the download's count goes on when a file vanishes under du or there is no folder yet, and a failure is told although the count has ended
cd "$(dirname "$0")/.." || exit 1
part() { grep "^$1" guest/omarchy/make.sh; }
got=$(bash -c "set -euo pipefail; T=/x n=0; $(part 'progress()'); $(part 'count()')"'
    sleep() { [ $((n += 1)) -le 5 ]; }
    du() { case $n in 1) return 1;; 3) echo "300 x"; return 1;; 5) echo "3000 x";; *) echo "$((n * 75)) x";; esac; }
    count' 2>&1 | xargs)
want="GNOMAC_PROGRESS 7 GNOMAC_PROGRESS 9 GNOMAC_PROGRESS 45"
said=$(bash -c "set -euo pipefail; $(part "trap 'kill"); true & loading=\$!; wait; false; echo went on" 2>&1)
[ "$got" = "$want" ] && [[ $said == "make.sh: failed at line "*": false" ]] && echo "make.sh: ok" || { echo "make.sh: WRONG: $got | $said"; exit 1; }
