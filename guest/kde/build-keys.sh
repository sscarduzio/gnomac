#!/bin/bash
# Builds kde-keys (KWin fake-input client) next to this script, and the library that names KWin's window, passes on what a trackpad's scrolling is, keeps KWin still while hidden, lets it pass pictures through, gets its colours right and has it draw only what changed. Run as the machine's user.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd); W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
X=/usr/share/plasma-wayland-protocols/fake-input.xml
wayland-scanner client-header "$X" "$W/fake-input-client-protocol.h"
wayland-scanner private-code "$X" "$W/fake-input-protocol.c"
cc -O2 -Wall -I"$W" -o "$W/kde-keys" "$HERE/kde-keys.c" "$W/fake-input-protocol.c" -lwayland-client
sudo -n install -m 755 "$W/kde-keys" "$HERE/kde-keys"
# KWin's file has a capability: for such a program only a set-user-id library in the system's own folder is preloaded
cc -O2 -Wall -fPIC -shared -o "$W/title.so" "$HERE/window-title.c" "$HERE/scroll.c" "$HERE/hidden.c" "$HERE/through.c" "$HERE/still.c" -lwayland-client -lwayland-server
sudo -n install -m 4755 "$W/title.so" /usr/lib64/libgnomac-title.so
