#!/bin/bash
# contexts-check.sh [SECONDS] [THREADS]: programs in Linux open and drop the Mac's GPU for a minute (some 8,000 times). None may fail: each would be a program,
# or the desktop at start, that finds no GPU ("vkCreateInstance failed (VK_ERROR_OUT_OF_HOST_MEMORY)"). Before virglrenderer patch 0005 1 in 3 did in this check, about 1 in 1,500 on a busy Mac
cd "$(dirname "$0")" || exit 1; n=$(wc -l < vm/win.log)
# The Mac's kernel looks for lost sockets whenever one closes: here all the time, by a program that does nothing else. Without it a bad server can pass
python3 -Ic 'import os, socket
while os.getppid() != 1: a, b = socket.socketpair(); a.close(); b.close()' & closer=$!; trap 'kill $closer' EXIT
./ssh.sh "VK_DRIVER_FILES=\$(ls /usr/share/vulkan/icd.d/virtio_icd*.json | head -1) python3 -I - ${1:-60} ${2:-4}" <<'P'; bad=$?
import ctypes as C, sys, threading, time
vk = C.CDLL('libvulkan.so.1'); end = time.time() + float(sys.argv[1]); n = 0; failed = {}; lock = threading.Lock()
class Info(C.Structure): _fields_ = [(k, t) for k, t in zip('tnfaclde', (C.c_int, C.c_void_p, C.c_uint, C.c_void_p, C.c_uint, C.c_void_p, C.c_uint, C.c_void_p))]
def go():
    global n
    while time.time() < end:
        i = C.c_void_p(); gpus = C.c_uint(0); r = vk.vkCreateInstance(C.byref(Info(t=1)), None, C.byref(i))  # 1: VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO
        if not r: r = vk.vkEnumeratePhysicalDevices(i, C.byref(gpus), None) or (0 if gpus.value else 'no GPU'); vk.vkDestroyInstance(i, None)
        with lock:
            n += 1
            if r: failed[r] = failed.get(r, 0) + 1
t = [threading.Thread(target=go) for _ in range(int(sys.argv[2]))]; [x.start() for x in t]; [x.join() for x in t]
print(f'{n} contexts, {sum(failed.values())} failed', failed or ''); sys.exit(n < 100 or bool(failed))
P
tail -n +$((n + 1)) vm/win.log | grep -m 2 -E 'failed to (send|dispatch)' && bad=1; [ $bad = 0 ] && echo ok || echo WRONG; exit $bad
