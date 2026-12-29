# open.py settings|fullscreen|update: the same in Gnomac on the Mac (src/bridge.rs). Through the engine: 2 is the Mac
import socket, sys
s = socket.socket(socket.AF_VSOCK)
s.connect((2, 5611))
s.sendall(sys.argv[1].encode())
