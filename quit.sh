#!/bin/bash
# quit.sh: closing the window with unsaved text open in Linux: Cancel keeps it all (WAIT=130: longer than KDE's own limit), Discard shuts Linux down. KDE has to be running at 1920 1200 with scale 2
cd "$(dirname "$0")"; c() { echo "$*" > vm/ctl; sleep 0.4; }; run() { pgrep -f '^./win vm/' >/dev/null; }; ed() { ./ssh.sh pgrep -x kwrite >/dev/null; }; bad=0; is() { [ "$2" = 0 ] && echo "$1: ok" || { echo "$1: WRONG"; bad=1; }; }
shot() { echo shot > vm/ctl; sleep 0.8; cp vm/shot.png vm/quit-$1.png; }
./kde.sh 'pkill -x kwrite; systemd-run --user --quiet kwrite'; sleep 4; c click 270 244; sleep 1; c click 480 300; for k in 4 14 37 37 31; do c key $k; done
c close; sleep 4; shot asked; ed && run; is "asks first (vm/quit-asked.png)" $?
c key 53; sleep 2; shot cancelled; sleep ${WAIT-28}; ed && run; is "Cancel keeps everything" $? # Escape
c close; sleep 4; c click 540 326; for i in $(seq 30); do run || break; sleep 0.5; done; ! run; is "Discard shuts down" $?
! grep -q "Linux did not" vm/win.log; is "by itself" $?; exit $bad
