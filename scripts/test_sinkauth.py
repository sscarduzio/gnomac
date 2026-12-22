#!/usr/bin/python3
# Self-check for guest/sinkauth.py (runs on the Mac or in CI): wrong token gets no answer, the right one gets
# "ok\n" from the handler, and a new authenticated client replaces the current one.
import os, socket, sys, tempfile, threading, time
sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..', 'guest'))
import sinkauth  # noqa: E402

sinkauth.TOKEN_PATH = os.path.join(tempfile.mkdtemp(), 'bridge.token')
tok = sinkauth.token()
assert len(tok) == 32 and sinkauth.token() == tok, 'token is made once and kept'
assert oct(os.stat(sinkauth.TOKEN_PATH).st_mode & 0o777) == '0o600'
open(sinkauth.TOKEN_PATH, 'w').close()  # a disk that was full
new = sinkauth.token(); assert len(new) == 32 and new != tok, 'an empty token is never accepted, but made again'
os.remove(sinkauth.TOKEN_PATH); made = []
ts = [threading.Thread(target=lambda: made.append(sinkauth.token())) for _ in range(8)]
[t.start() for t in ts]; [t.join() for t in ts]
assert len(set(made)) == 1, 'services starting together agree on one token'
tok = sinkauth.token()
gone = []
def handle(c):
    sinkauth.ack(c)
    while c.recv(100):
        pass
    gone.append(c)
s = socket.socket(); s.bind(('127.0.0.1', 0)); port = s.getsockname()[1]; s.close()
threading.Thread(target=sinkauth.serve, args=(port, 'test', handle), daemon=True).start()
time.sleep(0.3)
def client(t):
    c = socket.create_connection(('127.0.0.1', port)); c.sendall((t + '\n').encode()); c.settimeout(2)
    try:
        return c, c.recv(3)
    except OSError:
        return c, b''
_, r = client('wrong'); assert r == b'', r
_, r = client(''); assert r == b'', r
a, r = client(tok); assert r == b'ok\n', r
b, r = client(tok); assert r == b'ok\n', r
a.settimeout(2); assert a.recv(10) == b'', 'the first client was replaced (closed)'
time.sleep(0.2); assert len(gone) == 1

# watch(): what a stand-in for pw-link says (file "links"; "-m" speaks when "bell" changes) and what the service is told
import subprocess  # noqa: E402
w = tempfile.mkdtemp()
put = lambda name, text: open(os.path.join(w, name), 'w').write(text)
put('pw-link', f'''#!/bin/bash
cd {w}; [ ! -e hang ] || exec sleep 60
if [ "$1" = -m ]; then echo start; while :; do [ ! -e bell ] || {{ rm bell; echo x; }}; sleep .05; done; fi
[ ! -e once ] || {{ o=$(cat once); rm once; [ "$o" = slow ] && exec sleep 60; exit 1; }}
cat links
''')
os.chmod(os.path.join(w, 'pw-link'), 0o755)
IDLE, USED = 'mac-camera:out\nother:out\n  |-> app:in\n', 'mac-camera:out\n  |-> app:in\n'
put('links', IDLE)
code = 'import sys, time; sys.path.insert(0, sys.argv[1]); import sinkauth; sinkauth.watch("mac-camera", lambda d: print("told", d, time.time(), flush=True))'
p = subprocess.Popen([sys.executable, '-c', code, os.path.dirname(sinkauth.__file__)], stdout=subprocess.PIPE, text=True, env=dict(os.environ, PATH=w + ':' + os.environ['PATH']))
told = lambda: p.stdout.readline().split()
assert told()[1] == 'False'
t = time.time(); put('links', USED); put('bell', ''); m = told(); assert m[1] == 'True' and float(m[2]) - t < 1, 'the bell is heard at once'
t = time.time(); put('links', IDLE)
while (m := told())[1] == 'True':
    pass
assert float(m[2]) - t < 3, 'without the bell, in use, it looks every 2 s'
# one answer missing or late, as on a busy machine: off at once, but the service stays, and with it the device
for how in 'drop', 'slow':
    put('links', IDLE); put('once', how); put('bell', '')
    while os.path.exists(os.path.join(w, 'once')):
        time.sleep(.05)
    time.sleep(8 if how == 'slow' else 2); assert p.poll() is None, f'idle, one answer ({how}): the service stays'
    put('links', USED); put('bell', '')
    while told()[1] != 'True':
        pass
    t = time.time(); put('once', how); put('bell', '')
    while (m := told())[1] == 'True':
        pass
    assert m[1] == 'False' and float(m[2]) - t < (6 if how == 'slow' else 1), f'in use, one answer ({how}): off at once'
    assert (m := told())[1] == 'True' and float(m[2]) - t < 8, f'in use, one answer ({how}): and on again'
put('links', 'other:out\n'); put('bell', '')
while (m := told())[0] == 'told':
    pass
assert 'mac-camera is gone' in ' '.join(m) and p.wait(5) == 1, 'without its node the service ends'
subprocess.run(['pkill', '-f', w])

print('sinkauth: ok')
