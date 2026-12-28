#!/bin/bash
# resize.sh: Linux's screen must follow the window (sizes in points; the screen has 2 pixels a point)
cd "$(dirname "$0")"; bad=0
now() { ./kde.sh 'kscreen-doctor -o' | sed 's/\x1b\[[0-9;]*m//g' | grep -oE '[0-9]+x[0-9]+@[0-9.]+\*' | cut -d@ -f1; }
for s in "1000 650" "1003 651" "700 420" "1400 800" "800 500"; do
    set -- $s; want=$(($1 * 2 / 8 * 8))x$(($2 * 2)); echo "size $s" > vm/ctl
    for i in $(seq 20); do sleep 0.2; [ "$(now)" = $want ] && break; done
    got=$(now); [ "$got" = $want ] && echo "$want ok" || { echo "wanted $want, got $got"; bad=1; }
done
exit $bad
