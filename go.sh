#!/bin/bash
# go.sh: rebuilds what changed, restarts Linux in the window (left running), starts KDE (WESTON=1: weston), says what happened
cd "$(dirname "$0")" || exit 1; W=$PWD
export PATH=$W/dep/venv/bin:/opt/homebrew/opt/bison/bin:/opt/homebrew/opt/flex/bin:/opt/homebrew/opt/llvm/bin:$PATH
for d in mesa virglrenderer; do ninja -C dep/$d/build install >/tmp/gk-$d.log 2>&1 || { grep -A5 -E "FAILED|error" /tmp/gk-$d.log | head -30; exit 1; }; done
make >/tmp/gk-win.log 2>&1 || { grep -A7 -E "error|Undefined" /tmp/gk-win.log | head -40; exit 1; }
if pgrep -f '^./win vm/' >/dev/null; then ./stop.sh || pkill -9 -f '^./win vm/'; sleep 0.5; fi
export GNOMAC_PASTEBOARD=${GNOMAC_PASTEBOARD-gnomac-krun-test$PWD} # tests leave the real clipboard alone; GNOMAC_PASTEBOARD= ./go.sh uses it
nohup ./run.sh "$@" >/dev/null 2>&1 &
for i in $(seq 30); do ./ssh.sh true && break; sleep 0.5; done
./ssh.sh "sudo timedatectl set-timezone $(readlink /etc/localtime | sed 's|.*zoneinfo/||')" # the Mac's time zone
if [ -n "$WESTON" ]; then ./ssh.sh 'cat > desk.sh; bash desk.sh 2>&1' < desk.sh >/tmp/gk-desk.log; else ./ssh.sh 'sudo systemctl start desk'; for i in $(seq 40); do ./ssh.sh 'pgrep -x plasmashell >/dev/null' && break; sleep 0.5; done; sleep 4; fi
sleep 2; sed '/by copy/d;/init_or/d' vm/win.log | tail -12 | cut -c1-180
[ -n "$WESTON" ] || grep -q "^picture 1:" vm/win.log || echo "WARNING: Linux draws in software, not on the Mac's GPU"
