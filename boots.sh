#!/bin/bash
# boots.sh [N]: starts and stops Linux N times; how long until ssh answers and until it is off. A start over 30 s is a failure: stays running, logs kept in vm/fail
cd "$(dirname "$0")"; export SERIAL=vm/serial.log GNOMAC_PASTEBOARD=gnomac-krun-test$PWD CPUS=${CPUS-9}
t() { python3 -c 'import time;print(time.time())'; }; d() { python3 -c "print('%.1f'%($2-$1))"; }
for n in $(seq ${1:-10}); do
    a=$(t); nohup ./run.sh 1600 1000 >/dev/null 2>&1 &
    until ./ssh.sh true; do sleep 0.2; b=$(t); [ $(d $a $b | cut -d. -f1) -ge 30 ] && { mkdir -p vm/fail; cp vm/serial.log vm/win.log vm/gv.log vm/fail/; sample $(pgrep -x win) 1 -f vm/fail/sample.txt >/dev/null 2>&1; echo "start $n FAILED"; exit 1; }; done
    b=$(t); [ -n "$DESK" ] && { ./ssh.sh 'sudo systemctl start desk'; sleep 4; }; b2=$(t); ./ssh.sh sudo poweroff; for i in $(seq 200); do pgrep -f '^./win vm/' >/dev/null || break; sleep 0.2; done; c=$(t)
    echo "start $n: up in $(d $a $b) s, off in $(d $b2 $c) s"; pgrep -f '^./win vm/' >/dev/null && { sample $(pgrep -x win) 1 -f vm/fail/off.txt >/dev/null 2>&1; cp vm/serial.log vm/fail/off-serial.log; pkill -x win; sleep 1; }
done
