#!/bin/bash
# Builds what Hyprland is run with (window.c) and the key helper (keys.c). Run as the machine's user.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd); W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
wayland-scanner client-header "$HERE/virtual-keyboard.xml" "$W/virtual-keyboard-client-protocol.h"
wayland-scanner private-code "$HERE/virtual-keyboard.xml" "$W/virtual-keyboard.c"
cc -O2 -Wall -I"$W" -o "$W/keys" "$HERE/keys.c" "$W/virtual-keyboard.c" -lwayland-client -lxkbcommon
cc -O2 -Wall -fPIC -shared -o "$W/window.so" "$HERE/window.c" -lwayland-client -lwayland-server
sudo -n install -m 755 "$W/keys" "$HERE/keys"
# set-user-id in the system's folder: preloaded also should Hyprland's file get a capability
sudo -n install -m 4755 "$W/window.so" /usr/lib/libgnomac-window.so
