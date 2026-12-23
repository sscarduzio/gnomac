#!/bin/bash
# Builds and runs test_hidden.c, on the Mac or in CI: hidden.c needs only these lines of libwayland's header.
set -euo pipefail
cd "$(dirname "$0")/.."
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
echo 'struct wl_proxy; const char *wl_proxy_get_class(struct wl_proxy *); void wl_proxy_destroy(struct wl_proxy *); struct wl_display;' > "$T/wayland-client-core.h"
cc -g -Wall -Wextra -Wno-unused-parameter -fsanitize=address,undefined -I "$T" -o "$T/test" scripts/test_hidden.c && "$T/test"
# and what e2e-hidden.sh makes of its numbers: 3 s shown, 45 s hidden with one or two frames a second, 6 s shown; the window's new size costs memory first
for i in $(seq 0 53); do f=48; [ "$i" -lt 3 ] || [ "$i" -ge 48 ] || f=$((i % 3)); echo "$((1000 + i)) $f"; done > "$T/frames"
for i in $(seq 0 53); do m=900; [ "$i" -ge 5 ] || m=480; echo "$((1000 + i)) $m"; done > "$T/memory"
[ "$(scripts/e2e-hidden.sh --judge 1000 "$T/frames" "$T/memory")" = "45 6 900 900 0" ] || { echo 'e2e-hidden.sh misjudges'; exit 1; }
echo "$((1000 + 20)) TOO MUCH" >> "$T/memory"; [[ $(scripts/e2e-hidden.sh --judge 1000 "$T/frames" "$T/memory") == *" 1" ]] || { echo 'e2e-hidden.sh misses too much memory'; exit 1; }
