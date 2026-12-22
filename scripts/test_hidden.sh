#!/bin/bash
# Builds and runs test_hidden.c, on the Mac or in CI: hidden.c needs only these lines of libwayland's header.
set -euo pipefail
cd "$(dirname "$0")/.."
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
echo 'struct wl_proxy; const char *wl_proxy_get_class(struct wl_proxy *); void wl_proxy_destroy(struct wl_proxy *); struct wl_display;' > "$T/wayland-client-core.h"
cc -g -Wall -Wextra -Wno-unused-parameter -fsanitize=address,undefined -I "$T" -o "$T/test" scripts/test_hidden.c && "$T/test"
