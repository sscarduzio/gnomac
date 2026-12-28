#!/bin/bash
# app-start.sh: what Gnomac Next.app runs. The app is only read; the machine is in vm/ in the data folder, where everything runs
R=$(cd "$(dirname "$0")" && pwd); M=${R%/*}/MacOS; D=${GNOMAC_DATA:-$HOME/Library/Application Support/Gnomac Next}
stop() { osascript -e 'on run a' -e 'display alert (item 1 of a) message (item 2 of a)' -e 'end run' "$@"; exit 1; }
pgrep -f '^./win vm/' >/dev/null && stop "Linux is already running" "Close its window first."
cd "$D" 2>/dev/null && [ -s vm/disk.qcow2 ] && [ -s vm/seed.iso ] && [ -s vm/key ] || stop "There is no Linux disk yet" "Gnomac Next needs disk.qcow2, seed.iso and key in the folder $D/vm. It cannot make them itself yet: setup.sh in its source does."
S=$D/vm/net.sock; rm -f "$S"; "$M/gvproxy" -mtu 1500 -ssh-port 2244 -listen-vfkit "unixgram://$S" -pid-file vm/gv.pid >vm/gv.log 2>&1 & g=$!
for i in $(seq 50); do [ -S "$S" ] && break; sleep 0.1; done
exec 9> >(cat >/dev/null; kill $g) # the window holds the other end: when it is gone, so is the network
(exec 9>&-; for i in $(seq 120); do "$R/ssh.sh" "sudo timedatectl set-timezone $(readlink /etc/localtime | sed 's|.*zoneinfo/||'); sudo systemctl start desk" && break; sleep 0.3; done) >/dev/null 2>&1 &
export VK_DRIVER_FILES=$R/kosmickrisp.json RENDER_SERVER_EXEC_PATH=$M/virgl_render_server EFI=$R/KRUN_EFI.silent.fd SERIAL=vm/serial.log CPUS=${CPUS-$(($(sysctl -n hw.ncpu)-1))}
exec -a ./win "$M/win" vm/disk.qcow2 vm/seed.iso "$S" 2880 1800 >vm/win.log 2>&1
