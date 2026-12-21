#!/bin/bash
# Builds kde-keys (KWin fake-input client) next to this script. Run as the machine's user.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd); W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
X=/usr/share/plasma-wayland-protocols/fake-input.xml
wayland-scanner client-header "$X" "$W/fake-input-client-protocol.h"
wayland-scanner private-code "$X" "$W/fake-input-protocol.c"
cc -O2 -Wall -I"$W" -o "$W/kde-keys" "$HERE/kde-keys.c" "$W/fake-input-protocol.c" -lwayland-client
sudo -n install -m 755 "$W/kde-keys" "$HERE/kde-keys"
