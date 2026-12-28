#!/bin/bash
# builds hold.cpp in Linux and has KWin load it: hold.sh [MS|sweep]   (setuid bit: KWin has a capability, so the loader takes nothing else)
cd "$(dirname "$0")"; ./ssh.sh 'cat > /tmp/hold.cpp' < hold.cpp
[ "$1" = sweep ] && F=-DSWEEP
./ssh.sh "set -e; g++ -O2 -fPIC -shared $F -o /tmp/libhold.so /tmp/hold.cpp \$(pkg-config --cflags Qt6Core) && sudo install -m 4755 /tmp/libhold.so /usr/lib64/libhold.so
mkdir -p /tmp/d; printf '[Service]\nEnvironment=LD_PRELOAD=libhold.so HOLD=${1:-25}\n' > /tmp/d/hold.conf; sudo install -Dm644 /tmp/d/hold.conf /etc/systemd/user/plasma-kwin_wayland.service.d/hold.conf; sync"
