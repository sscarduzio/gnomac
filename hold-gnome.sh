#!/bin/bash
# builds hold-gnome.c in Linux and has gnome-shell load it
cd "$(dirname "$0")"; ./ssh.sh 'cat > /tmp/hold-gnome.c' < hold-gnome.c
./ssh.sh "set -e; gcc -Wall -O2 -fPIC -shared -Wl,-z,lazy -o /tmp/libhold-gnome.so /tmp/hold-gnome.c; sudo install -m 755 /tmp/libhold-gnome.so /usr/lib64/libhold-gnome.so
printf '[Service]\nEnvironment=LD_PRELOAD=libhold-gnome.so CLUTTER_PAINT=disable-dynamic-max-render-time\n' > /tmp/gnomac.conf; sudo install -Dm644 /tmp/gnomac.conf '/etc/systemd/user/org.gnome.Shell@.service.d/gnomac.conf'; sync"
