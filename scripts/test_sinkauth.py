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

print('sinkauth: ok')
