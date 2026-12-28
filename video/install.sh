#!/bin/bash
# builds the VA-API driver in Linux and puts it where libva looks before Mesa's own
cd "$(dirname "$0")" && ../ssh.sh 'cat > /tmp/v.c' < gnomac_drv_video.c
../ssh.sh 'set -e; rpm -q libva-devel >/dev/null || sudo dnf -yq install libva-devel; gcc -O2 -Wall -Wno-unused-parameter -fPIC -shared -fvisibility=hidden -o /tmp/v.so /tmp/v.c
sudo install -Dm755 /tmp/v.so /usr/lib64/dri-freeworld/virtio_gpu_drv_video.so; sync'
