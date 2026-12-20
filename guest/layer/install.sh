#!/bin/bash
# Build and install VK_LAYER_ORB_no_uint8_index for the current user. OrbStack's GPU (Venus -> Metal) advertises
# 8-bit index buffers but draws nothing with them (orbstack/orbstack#2851); GNOME Shell's text uses them. The layer
# hides the capability on the OrbStack device so zink widens indices itself. ORB_FIX_UINT8_DISABLE=1 turns it off.
set -euo pipefail
src=$(cd "$(dirname "$0")" && pwd); lib=$HOME/.local/lib/orb-uint8-layer; man=$HOME/.local/share/vulkan/implicit_layer.d
mkdir -p "$lib" "$man"
cc -O2 -Wall -fPIC -shared -fvisibility=hidden -o "$lib/liborb_uint8_layer.so.tmp" "$src/orb_uint8_layer.c" -lpthread
mv "$lib/liborb_uint8_layer.so.tmp" "$lib/liborb_uint8_layer.so"
cat > "$man/orb_uint8_layer.json" <<JSON
{
  "file_format_version": "1.2.0",
  "layer": {
    "name": "VK_LAYER_ORB_no_uint8_index",
    "type": "GLOBAL",
    "library_path": "$lib/liborb_uint8_layer.so",
    "api_version": "1.4.341",
    "implementation_version": "1",
    "description": "Hide VK_{KHR,EXT}_index_type_uint8 on OrbStack Venus (host drops UINT8 index draws)",
    "functions": { "vkNegotiateLoaderLayerInterfaceVersion": "vkNegotiateLoaderLayerInterfaceVersion" },
    "disable_environment": { "ORB_FIX_UINT8_DISABLE": "1" }
  }
}
JSON
