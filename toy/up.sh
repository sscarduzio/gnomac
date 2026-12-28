cd /private/tmp/claude-501/s/658069049275/scratchpad/krun; rm -f /tmp/krun-*.sock
gvproxy -mtu 1500 -ssh-port 2244 -listen-vfkit unixgram:///tmp/krun-net.sock -pid-file gv.pid >gv.log 2>&1 &
sleep 1
VK_DRIVER_FILES=$HOME/src/wl-iosurface/prefix/share/vulkan/icd.d/kosmickrisp_mesa_icd.aarch64.json DYLD_LIBRARY_PATH=$PWD/vk SHARE_LOG=$PWD/share.log DYLD_INSERT_LIBRARIES=$PWD/share.dylib krunkit --cpus 4 --memory 8192 --pidfile kk.pid --log-file kk.log --restful-uri unix:///tmp/krun-api.sock --device virtio-blk,path=$PWD/disk.qcow2,format=qcow2 --device virtio-blk,path=$PWD/seed.iso,format=raw --device virtio-net,unixSocketPath=/tmp/krun-net.sock,mac=5a:94:ef:e4:0c:ee --device virtio-serial,logFilePath=$PWD/serial.log --device virtio-gpu,width=1920,height=1080 --device virtio-rng >kk.out 2>&1 &
wait
