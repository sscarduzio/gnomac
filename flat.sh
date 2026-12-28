#!/bin/bash
# flat.sh [TIMES]: flat.c on the Mac's GPU and in software; any difference is a wrong picture. Run it with Firefox drawing: races need a busy GPU
cd "$(dirname "$0")"; ./ssh.sh 'cat > /tmp/flat.c' < flat.c
./kde.sh 'rpm -q mesa-libEGL-devel >/dev/null || sudo dnf install -yq mesa-libEGL-devel mesa-libGL-devel libglvnd-devel >/dev/null 2>&1; gcc -O1 -w -o /tmp/flat /tmp/flat.c -lEGL -lGL || exit 1; export EGL_PLATFORM=surfaceless
env -u MESA_LOADER_DRIVER_OVERRIDE LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe /tmp/flat 2>/dev/null | grep ^how > /tmp/sw.txt
for i in $(seq '${1:-20}'); do /tmp/flat 2>/dev/null | grep ^how > /tmp/gpu.txt; echo "ran $(wc -l < /tmp/gpu.txt)"; diff /tmp/gpu.txt /tmp/sw.txt | grep "^<"; done > /tmp/all.txt
echo "$(awk "/^ran/{n+=\$2} END{print n}" /tmp/all.txt) pictures, $(grep -c "^<" /tmp/all.txt) wrong"; grep "^<" /tmp/all.txt | cut -d: -f1 | sort | uniq -c | head; [ "$(wc -l < /tmp/sw.txt)" = 90 ] && ! grep -q "^<" /tmp/all.txt'
