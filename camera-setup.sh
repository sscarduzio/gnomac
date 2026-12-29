#!/bin/bash
# camera-setup.sh (once): the Mac's camera (camera.m) as a USB webcam in Linux, connected at each start
cd "$(dirname "$0")" || exit 1; ./ssh.sh 'bash -s' <<'L'
set -e; rpm -q kernel-modules-extra-$(uname -r) >/dev/null || sudo dnf install -yq kernel-modules-extra-$(uname -r) </dev/null
sudo mkdir -p /opt/gnomac; sudo tee /opt/gnomac/camera.py >/dev/null <<X
import socket
s = socket.socket(socket.AF_VSOCK)
for size in 2, 0: s.setsockopt(socket.AF_VSOCK, size, 4 << 20)  # the most it may take, and what it takes: a picture must fit
s.connect((2, 5610))  # the Mac: win, camera.m
open("/sys/devices/platform/vhci_hcd.0/attach", "wb", 0).write(b"8 %d 1 5" % s.fileno())  # port 8, USB 3; the kernel keeps the socket
X
sudo tee /etc/systemd/system/mac-camera.service >/dev/null <<X
[Unit]
Description=The Mac camera
[Service]
Type=oneshot
RemainAfterExit=yes
ExecStartPre=/usr/sbin/modprobe -a vhci-hcd uvcvideo
ExecStart=/usr/bin/python3 /opt/gnomac/camera.py
ExecStop=/bin/sh -c "echo 8 > /sys/devices/platform/vhci_hcd.0/detach"
[Install]
WantedBy=multi-user.target
X
# Firefox would ask for the camera through the desktop, which keeps a "no" for ever, also when its question was only closed. This way it asks by itself, for each site
echo 'pref("media.webrtc.camera.allow-pipewire", false);' | sudo tee /usr/lib64/firefox/browser/defaults/preferences/00-gnomac.js >/dev/null
sudo systemctl daemon-reload; sudo systemctl enable -q mac-camera; sudo systemctl restart mac-camera; sleep 2; cat /sys/class/video4linux/video0/name
L
