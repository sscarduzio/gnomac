# shellcheck shell=bash
# Inside the machine: taps these keys (evdev codes; "29+125" holds 29 while 125 is tapped) through the key bridge, as
# Gnomac sends them. No argument: only connects.
python3 - "$@" <<'PY'
import os, socket, sys, time
s = socket.create_connection(('127.0.0.1', 5602), 5)
s.sendall(open(os.path.expanduser('~/.config/gnomac/bridge.token')).read().strip().encode() + b'\n')
assert s.recv(3) == b'ok\n', 'key-sink did not accept'
for a in sys.argv[1:]:
    ks = [int(k) for k in a.split('+')]
    for k in ks: s.sendall(f'{k} 1\n'.encode()); time.sleep(.03)
    for k in reversed(ks): s.sendall(f'{k} 0\n'.encode()); time.sleep(.03)
time.sleep(.3)
PY
