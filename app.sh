#!/bin/bash
# app.sh COMMAND: runs a Linux app on the desktop in the window
cd "$(dirname "$0")"; exec ./ssh.sh "sudo env WAYLAND_DISPLAY=\$(sudo ls /run/user/0 | grep -m1 'wayland-[0-9]*\$') XDG_RUNTIME_DIR=/run/user/0 VK_LOADER_DRIVERS_SELECT='*virtio*' MESA_LOADER_DRIVER_OVERRIDE=zink $*"
