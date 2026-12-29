#!/bin/bash
# run.sh [WIDTH HEIGHT]: the machine in vm/, its screen in a window, ssh on port 2244 (ssh.sh)
cd "$(dirname "$0")" || exit 1
pgrep -f '^./win vm/' >/dev/null && { echo 'already running: ./stop.sh first'; exit 1; }
exec 8>>vm/lock; lockf -s -t 0 8 || { echo 'already running, as the app: close it first'; exit 1; }; echo 2244 >vm/port
S=/tmp/gnomac-krun.sock; rm -f $S
dep/pfx/bin/gvproxy -mtu 1500 -ssh-port 2244 -listen-vfkit unixgram://$S -pid-file vm/gv.pid 8>&- >vm/gv.log 2>&1 & g=$!
trap 'kill $g' EXIT
for i in $(seq 50); do [ -S $S ] && break; sleep 0.1; done; [ -S $S ] || { cat vm/gv.log; exit 1; }
VK_DRIVER_FILES=${VK_DRIVER_FILES-$PWD/dep/pfx/share/vulkan/icd.d/kosmickrisp_mesa_icd.aarch64.json} DYLD_FALLBACK_LIBRARY_PATH=/opt/homebrew/lib \
    ./win "${DISK:-vm/disk.qcow2}" vm/seed.iso $S "${1:-1920}" "${2:-1200}" 2>&1 | tee vm/win.log
