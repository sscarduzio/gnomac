#!/bin/bash
# Give Flatpak apps the OrbStack GPU (Venus Vulkan). Flathub's GL.default for aarch64 ships no virtio/Venus driver,
# so apps fall back to llvmpipe. This puts the machine's own Venus driver into an unmanaged GL.host extension.
# Run inside the machine as the normal user; re-run after a Mesa update (dnf upgrade) or a new runtime branch.
set -e
for BR in ${BRANCHES:-26.08}; do
  D=~/.local/share/flatpak/extension/org.freedesktop.Platform.GL.host/aarch64/$BR
  mkdir -p "$D/lib" "$D/vulkan/icd.d"
  cp -L /usr/lib64/libvulkan_virtio.so /usr/lib64/libdisplay-info.so.3 "$D/lib/"
  cat > "$D/vulkan/icd.d/virtio_icd.aarch64.json" <<EOF
{"file_format_version":"1.0.1","ICD":{"api_version":"1.4.363","library_arch":"64","library_path":"/usr/lib/aarch64-linux-gnu/GL/host/lib/libvulkan_virtio.so"}}
EOF
  echo "installed $D"
done
