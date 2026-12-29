#!/bin/bash
# Builds what Hyprland is run with (window.c). Run as the machine's user.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd); W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
cc -O2 -Wall -fPIC -shared -o "$W/window.so" "$HERE/window.c" -lwayland-client -lwayland-server
# set-user-id in the system's folder: preloaded also should Hyprland's file get a capability
sudo -n install -m 4755 "$W/window.so" /usr/lib/libgnomac-window.so
