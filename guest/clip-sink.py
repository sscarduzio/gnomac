#!/usr/bin/python3
# Guest side of Gnomac's shared clipboard (KDE Plasma: nested KWin doesn't forward the Mac's clipboard at all).
# Authenticated by sinkauth.py; after the handshake both directions carry frames: 1 byte kind ('t' UTF-8 text,
# 'p' PNG), 4 bytes big-endian length, data. Mac -> Plasma: wl-copy. Plasma -> Mac: wl-paste --watch reports a change.
# Never logs contents. Copies marked secret (KWallet, KeePassXC: x-kde-passwordManagerHint) stay in Linux.
# Usage: clip-sink.py <port>
import hashlib, os, re, select, signal, struct, subprocess, sys, threading
import sinkauth
MAX = 10 * 1024 * 1024
TEXT = ('text/plain;charset=utf-8', 'UTF8_STRING', 'text/plain')
MIME = {b't': 'text/plain;charset=utf-8', b'p': 'image/png'}

def plasma_env():
    out = subprocess.run(['systemctl', '--user', 'show-environment'], capture_output=True, text=True).stdout
    m = re.search(r'^WAYLAND_DISPLAY=(\S+)$', out, re.M)
    if not m or subprocess.run(['pgrep', '-xu', str(os.getuid()), 'plasmashell'], stdout=subprocess.DEVNULL).returncode:
        raise RuntimeError('Plasma is not running')
    return dict(os.environ, WAYLAND_DISPLAY=m.group(1), XDG_RUNTIME_DIR=f'/run/user/{os.getuid()}')

def digest(kind, data):
    return hashlib.sha256(kind + data).digest()

def current(env):
    """(kind, data) of Plasma's clipboard, or None: empty, secret, too big, or neither text nor an image."""
    def paste(*a):
        return subprocess.run(['wl-paste', *a], env=env, capture_output=True, timeout=10).stdout
    types = paste('-l').decode(errors='replace').split('\n')
    if 'x-kde-passwordManagerHint' in types:
        return None
    text = next((t for t in TEXT if t in types), None)
    if not text and 'image/png' not in types:
        return None
    kind, data = (b't', paste('-n', '-t', text)) if text else (b'p', paste('-n', '-t', 'image/png'))
    return (kind, data) if 0 < len(data) <= MAX else None

def read_exact(f, n):
    d = f.read(n)
    if len(d) != n:
        raise EOFError
    return d

def serve(conn):
    env = plasma_env()
    lock = threading.Lock()
    now = current(env)
    last = [digest(*now) if now else None]  # what both sides already have: never sent back (no echo loop)
    # one line per change; the shell drops the data, current() picks the type
    watch = subprocess.Popen(['wl-paste', '--watch', 'sh', '-c', 'cat >/dev/null; echo'], env=env, stdout=subprocess.PIPE)

    def to_mac():
        try:
            while os.read(watch.stdout.fileno(), 4096):
                while select.select([watch.stdout], [], [], 0.05)[0]:  # several changes at once: only the newest
                    if not os.read(watch.stdout.fileno(), 4096):
                        break
                with lock:
                    c = current(env)
                    if not c or digest(*c) == last[0]:
                        continue
                    last[0] = digest(*c)
                conn.sendall(c[0] + struct.pack('>I', len(c[1])) + c[1])
        except (OSError, subprocess.TimeoutExpired):
            pass
        finally:  # Plasma ended: drop the connection, Gnomac reconnects when it is back
            try:
                conn.shutdown(2)
            except OSError:
                pass

    f = conn.makefile('rb')
    sinkauth.ack(conn)
    threading.Thread(target=to_mac, daemon=True).start()
    print('clip-sink: client connected', flush=True)
    try:
        while True:
            kind, n = struct.unpack('>cI', read_exact(f, 5))
            if kind not in MIME or n > MAX:
                raise ValueError('bad frame')
            data = read_exact(f, n)
            with lock:
                if digest(kind, data) != last[0]:
                    last[0] = digest(kind, data)
                    # wl-copy stays in the background to serve the data until something else is copied
                    subprocess.run(['wl-copy', '-t', MIME[kind]], env=env, input=data, timeout=10,
                                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except EOFError:
        pass
    finally:
        watch.terminate()
        watch.wait()
        print('clip-sink: client gone', flush=True)

if __name__ == '__main__':
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    sinkauth.serve(int(sys.argv[1]), 'clip-sink', serve)
