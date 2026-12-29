# The Mac's camera as a USB webcam in Linux: hands the kernel a connection to it (camera.m in the engine, gnomac-krun, camera-setup.sh)
import socket
s = socket.socket(socket.AF_VSOCK)
for size in 2, 0: s.setsockopt(socket.AF_VSOCK, size, 4 << 20)  # the most it may take, and what it takes: a picture must fit
s.connect((2, 5610))  # the Mac: win, camera.m
open("/sys/devices/platform/vhci_hcd.0/attach", "wb", 0).write(b"8 %d 1 5" % s.fileno())  # port 8, USB 3; the kernel keeps the socket
