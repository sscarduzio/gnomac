#!/bin/bash
# Build and install VK_LAYER_ORB_no_uint8_index. OrbStack's GPU (Venus -> Metal) advertises 8-bit index buffers but
# draws nothing with them (orbstack/orbstack#2851); GNOME Shell's text uses them. The layer hides the capability on the
# OrbStack device so zink widens indices itself, and a 10-bit format from KWin. ORB_FIX_UINT8_DISABLE=1 turns it off.
# System-wide: KWin's file has a capability, and for such programs the Vulkan loader ignores layers in the home folder.
set -euo pipefail
src=$(cd "$(dirname "$0")" && pwd); lib=/usr/local/lib/gnomac; man=/etc/vulkan/implicit_layer.d
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
cc -O2 -Wall -fPIC -shared -fvisibility=hidden -o "$T/liborb_uint8_layer.so" "$src/orb_uint8_layer.c" -lpthread
cat > "$T/orb_uint8_layer.json" <<JSON
{
  "file_format_version": "1.2.0",
  "layer": {
    "name": "VK_LAYER_ORB_no_uint8_index",
    "type": "GLOBAL",
    "library_path": "$lib/liborb_uint8_layer.so",
    "api_version": "1.4.341",
    "implementation_version": "1",
    "description": "Hide what OrbStack's GPU offers but draws wrong: 8-bit indices, and 10-bit color for KWin",
    "functions": { "vkNegotiateLoaderLayerInterfaceVersion": "vkNegotiateLoaderLayerInterfaceVersion" },
    "disable_environment": { "ORB_FIX_UINT8_DISABLE": "1" }
  }
}
JSON
sudo -n install -D -m 755 "$T/liborb_uint8_layer.so" "$lib/liborb_uint8_layer.so"
sudo -n install -D -m 644 "$T/orb_uint8_layer.json" "$man/orb_uint8_layer.json"
# where 0.2.0 and older put it
rm -rf ~/.local/lib/orb-uint8-layer ~/.local/share/vulkan/implicit_layer.d/orb_uint8_layer.json
