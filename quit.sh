#!/bin/bash
# quit.sh: closing the window with unsaved text open in Linux: Cancel keeps it all (WAIT=130: longer than KDE's own limit), Discard shuts Linux down.
cd "$(dirname "$0")"; c() { echo "$*" > vm/ctl; sleep 0.4; }; run() { pgrep -f '^./win vm/' >/dev/null; }; ed() { ./ssh.sh pgrep -x kwrite >/dev/null; }; bad=0; is() { [ "$2" = 0 ] && echo "$1: ok" || { echo "$1: WRONG"; bad=1; }; }
asks() { ./kde.sh "busctl --user call org.kde.KWin /WindowsRunner org.kde.krunner1 Match s 'Close Document'" | grep -q 'Close Document'; } # KWin has a window of that name
shot() { echo shot > vm/ctl; sleep 0.8; cp vm/shot.png vm/quit-$1.png; }
c size 960 600; sleep 2; ./kde.sh 'pkill -x kwrite; systemd-run --user --quiet kwrite'; sleep 4; c click 270 244; sleep 1; c click 480 300; for k in 4 14 37 37 31; do c key $k; done
c close; sleep 4; shot asked; asks; is "asks first (vm/quit-asked.png)" $?
c key 53; sleep 2; shot cancelled; sleep ${WAIT-31}; ed && run && ! asks; is "Cancel keeps everything" $? # Escape. Under 30 s after the first close, the next brings the Mac's own question
c close; sleep 4; asks; is "asks again" $?; c click 540 326; for i in $(seq 30); do run || break; sleep 0.5; done; ! run; is "Discard shuts down" $?
! grep -q "Linux did not" vm/win.log; is "by itself" $?; exit $bad
