#!/bin/bash
# sleep.sh: waits up to an hour for a real sleep of the Mac (lid closed, unplugged if something like caffeinate -s runs), then checks that Linux carries on: clock, network, clipboard, pictures, timers, no crash
cd "$(dirname "$0")"
off() { python3 -c "import subprocess,time;a=time.time();x=float(subprocess.run(['./ssh.sh','date +%s.%N'],capture_output=True,text=True).stdout or 0);b=time.time();print('clock off by %.2f s'%(x-(a+b)/2))"; }
b=$(./ssh.sh cat /proc/sys/kernel/random/boot_id); p=$(pgrep -x win); echo "before: $(date +%T), $(off)"; s=$(date +%s)
python3 -c "
import time
w,m=time.time(),time.monotonic()
for _ in range(7200):
    time.sleep(.5); d=(time.time()-w)-(time.monotonic()-m)
    if d>5: print('slept %.0f s'%d); break
else: raise SystemExit('did not sleep')" || exit 1
echo "awake: $(date +%T)"; for i in 1 3 6; do sleep $i; echo "after another $i s: $(off)"; done
[ "$p" = "$(pgrep -x win)" ] && echo "same program" || echo "PROGRAM GONE"; [ "$b" = "$(./ssh.sh cat /proc/sys/kernel/random/boot_id)" ] && echo "same Linux" || echo "LINUX RESTARTED"
./ssh.sh 'curl -sm5 -o /dev/null -w "web %{http_code}\n" https://fedoraproject.org; ./j 2>/dev/null; sudo dmesg | tail -200 | grep -iE "stall|lockup|hung|virtio.*err|timed out" | tail -5; ps -eo comm | grep -cE "^(kwin_wayland|plasmashell)$"'
./clip.sh; sleep 5; grep "a second" vm/win.log | tail -2; grep -iE "error|panic" vm/win.log | tail -3
