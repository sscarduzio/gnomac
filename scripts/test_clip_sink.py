#!/usr/bin/python3
# Self-check for guest/clip-sink.py's rules (runs on the Mac or in CI, with a pretend Plasma clipboard): what is
# reported to the Mac, what isn't, and that the same text copied again after a secret is.
import importlib.util, os, socket, struct, sys, tempfile, time
G = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'guest')
sys.path.insert(0, G)
spec = importlib.util.spec_from_file_location('clip_sink', os.path.join(G, 'clip-sink.py'))
sink = importlib.util.module_from_spec(spec); spec.loader.exec_module(sink)

plasma = (False, None)  # what current() finds: (is anything copied, (kind, data) or None when it must not be sent)
sink.current = lambda env: plasma
sink.copy = lambda env, kind, data: globals().update(plasma=(True, (kind, data)))
def linux_copies(some, clip):
    globals().update(plasma=(some, clip)); board.report()

def frames(s):
    """Everything received within a moment."""
    s.settimeout(0.2); got = b''
    try:
        while d := s.recv(65536):
            got += d
    except TimeoutError:
        pass
    out = []
    while got:
        kind, n = struct.unpack('>cI', got[:5]); out.append((kind, got[5:5 + n])); got = got[5 + n:]
    return out

def connect():
    mac, ours = socket.socketpair(); board.attach(ours); assert mac.recv(3) == b'ok\n'; return mac, ours

board = sink.Clipboard()
try:
    connect(); raise SystemExit('connected without Plasma')
except RuntimeError:
    pass
board.start({})
mac, ours = connect()
assert frames(mac) == [(b'a', b'')], 'nothing in the clipboard yet'
A, B = (b't', b'A'), (b't', b'B')
linux_copies(True, A); assert frames(mac) == [A]
board.put(*B); board.report(); assert frames(mac) == [], 'no echo of what came from the Mac'
linux_copies(True, None); assert frames(mac) == [], 'a secret stays'
linux_copies(True, B); assert frames(mac) == [B], 'copied again after a secret: the Mac may hold another one by now'
board.put(*A); board.report(); board.report(); assert frames(mac) == [], 'reported twice: still ours'
time.sleep(1.1); linux_copies(True, A); board.report(); assert frames(mac) == [A], 'a later copy of it is news, once'
time.sleep(1.1); board.detach(ours); mac, ours = connect()
assert frames(mac) == [(b'a', b'1')], 'how old the clipboard is, not its contents'
linux_copies(False, None); board.detach(ours); mac, ours = connect(); assert frames(mac) == [(b'a', b'')], 'emptied'
globals().update(plasma=(True, A)); board.detach(); assert mac.recv(1) == b'', 'Plasma ended: disconnected'
board.start({}); mac, ours = connect(); board.report(); assert [f[0] for f in frames(mac)] == [b'a'], 'what was there at the start is not news'
with tempfile.TemporaryDirectory(dir='/tmp') as run:  # a short path: a socket's may have 104 characters
    def compositor(name):
        s = socket.socket(socket.AF_UNIX); s.bind(f'{run}/{name}'); s.listen(); return s
    sink.sinkauth.desktop = lambda: 'kde'
    orbstack, kwin = compositor('wayland-0'), compositor('wayland-1'); open(f'{run}/wayland-1.lock', 'w').close()
    assert sink.listening(run)
    kwin.close(); assert os.path.exists(f'{run}/wayland-1') and not sink.listening(run), 'killed: its socket stays, nobody answers'
    again = compositor('wayland-2'); assert sink.listening(run)
    again.close(); sink.sinkauth.desktop = lambda: 'gnome'; assert sink.listening(run), 'GNOME is wayland-0'
print('clip-sink: ok')
