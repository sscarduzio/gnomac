#!/bin/bash
# builds the VA-API driver in Linux and puts it where libva looks before Mesa's own, and gets Firefox an H.264 that uses it
cd "$(dirname "$0")" && ../ssh.sh 'cat > /tmp/v.c' < gnomac_drv_video.c
../ssh.sh 'set -e; rpm -q libva-devel >/dev/null || sudo dnf -yq install libva-devel; gcc -O2 -Wall -Wno-unused-parameter -fPIC -shared -fvisibility=hidden -o /tmp/v.so /tmp/v.c
sudo install -Dm755 /tmp/v.so /usr/lib64/dri-freeworld/virtio_gpu_drv_video.so; sync' || exit 1
# Fedora's own libavcodec has no H.264 for the chip, and Firefox then decodes it in software: RPM Fusion's goes beside it, and every program that uses libavcodec takes that one.
# From their servers to this machine, never with Gnomac: H.264 is patented in places. Without it everything else still works
../ssh.sh 'rpm -q libavcodec-freeworld >/dev/null || { sudo dnf -yq install https://download1.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm && sudo dnf -yq install libavcodec-freeworld; } </dev/null >/tmp/dnf.log 2>&1 ||
    { tail -3 /tmp/dnf.log; echo "no libavcodec-freeworld: Firefox decodes H.264 in software (video/install.sh tries again)"; }; sync'
