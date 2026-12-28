#!/bin/bash
# kde.sh COMMAND: runs a program on the KDE desktop
cd "$(dirname "$0")"; exec ./ssh.sh "export XDG_RUNTIME_DIR=/run/user/\$(id -u) WAYLAND_DISPLAY=wayland-1 \$(cat /etc/environment | xargs -d '\\n'); $*"
