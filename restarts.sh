#!/bin/bash
# [FULL=1] [SIZE='3600 2260'] restarts.sh [N]: stops Linux and starts it again at once, N times; a start that does not answer in 25 s is a failure
cd "$(dirname "$0")"; export SERIAL=vm/serial.log GNOMAC_PASTEBOARD=gnomac-krun-test$PWD CPUS=${CPUS-9}; bad=0
for n in $(seq ${1:-6}); do
    pgrep -f '^./win vm/' >/dev/null && { ./stop.sh || exit 1; }
    nohup ./run.sh ${SIZE-1600 1000} >vm/run.log 2>&1 & s=$SECONDS
    until ./ssh.sh true; do sleep 0.2; [ $((SECONDS - s)) -ge 25 ] && { bad=$((bad+1)); f=vm/fail/$(date +%H%M%S); mkdir -p $f; p=$(pgrep -f '^./win vm/'); [ -n "$p" ] && sample $p 2 -f $f/sample.txt >/dev/null 2>&1; ps -o pid,stat,time,command -p "${p:-1}" >$f/ps; cp vm/*.log $f/; echo "start $n FAILED: $f $(tail -1 vm/run.log)"; pkill -f '^./win vm/'; sleep 2; break; }; done
done
echo "$bad failed"; [ $bad = 0 ]
