#!/bin/bash
# run.sh [WIDTH HEIGHT]: the machine in vm/, its screen in a window, ssh.sh reaches it (port in vm/port)
cd "$(dirname "$0")" || exit 1
pgrep -f '^./win vm/' >/dev/null && { echo 'already running: ./stop.sh first'; exit 1; }
exec 8>>vm/lock; lockf -s -t 0 8 || { echo 'already running, as the app: close it first'; exit 1; }
S=/tmp/gnomac-krun.sock; mv -f vm/win.log vm/win.old.log 2>/dev/null
# the first free port that is really ours: another Linux may take the same one in the same moment
for p in $(seq 2244 2299); do nc -z 127.0.0.1 $p 2>/dev/null && continue; rm -f $S
    dep/pfx/bin/gvproxy -mtu 65520 -ssh-port $p -listen-vfkit unixgram://$S -pid-file vm/gv.pid 8>&- >vm/gv.log 2>&1 & g=$!
    for i in $(seq 50); do lsof -nP -a -p $g -iTCP:$p -sTCP:LISTEN >/dev/null 2>&1 && [ -S $S ] && break 2; kill -0 $g 2>/dev/null || break; sleep 0.1; done; kill $g 2>/dev/null
done; trap 'kill $g' EXIT; echo $p >vm/port
[ -S $S ] || { cat vm/gv.log; exit 1; }
./ports.sh $g 8>&- >vm/ports.log 2>&1 &
export CAMERA=${CAMERA-1} MIC=${MIC-1} # the app's switches; without them Linux gets neither
export KRUN_SND_MIC=${KRUN_SND_MIC-tone} GNOMAC_CAMERA=${GNOMAC_CAMERA-fake} # a made-up tone and picture, or tests would record whoever is near. KRUN_SND_MIC= GNOMAC_CAMERA= ./run.sh: the Mac's own
RENDER_SERVER_EXEC_PATH=$PWD/dep/pfx/libexec/virgl_render_server SERIAL=vm/serial.log VK_DRIVER_FILES=${VK_DRIVER_FILES-$PWD/dep/pfx/share/vulkan/icd.d/kosmickrisp_mesa_icd.aarch64.json} DYLD_FALLBACK_LIBRARY_PATH=/opt/homebrew/lib \
    ./win "${DISK:-vm/disk.qcow2}" vm/seed.iso $S "${1:-1920}" "${2:-1200}" 2>&1 | tee vm/win.log
