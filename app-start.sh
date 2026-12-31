#!/bin/bash
# app-start.sh [MACHINE FOLDER]: start.sh in the app. Runs Linux from that folder until it is off. The app itself is only read
# Ends with 0: Linux is off; 10: it wants to be started again; 11: it is running already; 12: disk, seed or key is missing (nothing is made here); 13: macOS did not close it off from the rest of the Mac, or it has no network; else it crashed, see win.log
R=$(cd "$(dirname "$0")" && pwd); M=${R%/*}/MacOS; D=${1:-${GNOMAC_DATA:-$HOME/Library/Application Support/Gnomac Next}/vm}
stop() { c=$1; shift; [ -t 2 ] || [ -n "$QUIET" ] || osascript -e 'on run a' -e 'display alert (item 1 of a) message (item 2 of a)' -e 'end run' "$@"; echo "$@" >&2; exit "$c"; }
cd -P "$D" 2>/dev/null && [ -s seed.iso ] && [ -s key ] && for d in disk.img disk.qcow2; do [ -s $d ] && break; done && [ -s $d ] || stop 12 "There is no Linux disk here" "Expected a disk, seed.iso and key in the folder $D. If they are on another disk, connect it first."
exec 8>>lock; lockf -s -t 0 8 || stop 11 "Linux is already running" "Close its window first."
ln -sfn . vm # ssh.sh, splash.m and clip.m say vm/
S=net.sock; V=$(/usr/bin/stat -f /.vol/%d/%i .); [ -d "$V/." ] || V=$PWD # this folder by macOS's short name, if its disk has these: a socket's path may have 104 bytes, and gvproxy takes only a full one
# the first free port that is really ours: another Linux may take the same one in the same moment
for p in $(seq 2244 2299); do nc -z 127.0.0.1 $p 2>/dev/null && continue; rm -f $S
    sandbox-exec -f "$R/wall.sb" -D ROLE=net -D "MACHINE=$PWD" -D "APP=${R%/Contents/*}" -D "TMP=$(cd "$(getconf DARWIN_USER_TEMP_DIR)" && pwd -P)" -D "RENDER=$M/gvproxy" "$M/gvproxy" -mtu 65520 -ssh-port $p -listen-vfkit "unixgram://$V/$S" -pid-file "$PWD/gv.pid" 8>&- >gv.log 2>&1 & g=$!
    for i in $(seq 50); do lsof -nP -a -p $g -iTCP:$p -sTCP:LISTEN >/dev/null 2>&1 && [ -S $S ] && break 2; kill -0 $g 2>/dev/null || break; sleep 0.1; done; kill $g 2>/dev/null
done; [ -S $S ] || stop 13 "Linux was not started" "Its network did not start: $PWD/gv.log says why."; echo $p >port
# a child that a taken-over window leaves may hold on to 9: without the window no network. Killed, so that it takes no file of the next Linux along
(exec 8>&-; while sleep 10; do kill -0 $$ || { kill -9 $g; exit; }; done) 2>/dev/null & w=$!
# the window holds the other end: when it is gone, so is the network. It may start no programs (wall.sb), but ask for these three
exec 9> >(exec 8>&-; while read -r x; do [ $SECONDS -ge ${t-0} ] || continue; t=$((SECONDS + 5)); case $x in
    (licences) open "$R/licences";; (accessibility) open 'x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility';;
    (settings) e=(); for k in ${!GNOMAC_*} HOME USER LOGNAME PATH SHELL TMPDIR LANG; do e+=("$k=${!k}"); done; env -i "${e[@]}" open -n ${GNOMAC_BACKGROUND+-g} "${R%/Contents/*}";; # -n: we are the same app to macOS, which would only bring us to the front; not what the app set for this Linux (TITLE, CPUS, FULL)
    esac; done; kill $g; rm -f "${TMPDIR%/}"/krun-net-$$-*.sock; pkill -P $w)
"$R/ports.sh" $g 8>&- 9>&- >ports.log 2>&1 &
export SHARE=${GNOMAC_SHARE:-$HOME/Gnomac}; mkdir -p "$SHARE"
(exec 8>&- 9>&-; for i in $(seq 120); do kill -0 $g || exit; "$R/ssh.sh" "sudo timedatectl set-timezone $(readlink /etc/localtime | sed 's|.*zoneinfo/||'); sudo mkdir -p '$SHARE'; mountpoint -q '$SHARE' || sudo mount -t virtiofs -o nosuid,nodev mac '$SHARE'; [ -e ~/Gnomac ] || ln -s '$SHARE' ~/Gnomac; systemctl cat desk >/dev/null 2>&1 || exit 0; sudo systemctl start desk" && break; sleep 0.3; done) >/dev/null 2>&1 &
export VK_DRIVER_FILES=$R/kosmickrisp.json VK_LOADER_LAYERS_DISABLE='~implicit~' RENDER_SERVER_EXEC_PATH=$M/virgl_render_server EFI=$R/KRUN_EFI.silent.fd SERIAL=serial.log CPUS=${CPUS-$(($(sysctl -n hw.ncpu)-1))}
mv -f win.log win.old.log 2>/dev/null; exec -a ./win "$M/win" vm/$d vm/seed.iso $S 2880 1800 "$PWD" >win.log 2>&1
