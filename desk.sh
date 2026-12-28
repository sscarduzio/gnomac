#!/bin/bash
# desk.sh: (in Linux) starts weston on the machine's screen, drawn by the Mac's GPU
cat > /tmp/w.sh <<X
export VK_LOADER_DRIVERS_SELECT="*virtio*" MESA_LOADER_DRIVER_OVERRIDE=zink XDG_RUNTIME_DIR=/run/user/0 LIBSEAT_BACKEND=seatd $EXTRA
mkdir -p /run/user/0; chmod 700 /run/user/0; rm -f /run/user/0/wayland-*
exec weston --backend=drm --renderer=gl --idle-time=0 --log=/tmp/weston.log
X
sudo pkill -x weston; sudo systemctl start seatd; sudo systemctl stop "getty@*" "kmsconvt@*" "autovt@*" kmscon 2>/dev/null; sleep 0.5
sudo setsid bash /tmp/w.sh >/tmp/w.out 2>&1 &
sleep 4; sudo grep -vE "format|modifier|^ {10,}|Command|Build|bug|https" /tmp/weston.log | tail -${LINES_:-40}; tail -5 /tmp/w.out; sudo dmesg | grep -iE "virtio_gpu|drm" | tail -5
