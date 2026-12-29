#!/usr/bin/python3
# Guest side of Gnomac's shared clipboard (KDE Plasma and Omarchy: nested KWin and Hyprland don't forward the Mac's clipboard at all).
# Authenticated by sinkauth.py; after the handshake both directions carry frames: 1 byte kind, 4 bytes big-endian
# length, data. Kinds: 't' UTF-8 text, 'p' PNG, and first, once, from here: 'a', how many seconds ago Plasma's clipboard
# last changed (empty: nothing in it), so a new connection doesn't replace a newer copy with an older one.
# Mac -> Plasma: wl-copy. Plasma -> Mac: wl-paste --watch reports each change, for as long as Plasma runs.
# Never logs contents. Copies marked secret (KWallet, KeePassXC: x-kde-passwordManagerHint) stay in Linux.
# Usage: clip-sink.py <port>
import glob, hashlib, os, select, signal, socket, struct, subprocess, sys, threading, time
import sinkauth
MAX = 10 * 1024 * 1024
TEXT = ('text/plain;charset=utf-8', 'UTF8_STRING', 'text/plain')
MIME = {b't': 'text/plain;charset=utf-8', b'p': 'image/png'}

def digest(clip):
    return hashlib.sha256(clip[0] + clip[1]).digest()

def frame(kind, data):
    return kind + struct.pack('>I', len(data)) + data

def current(env):
    """(is anything copied, (kind, data) of it or None: secret, too big, or neither text nor an image)."""
    def paste(*a):
        return subprocess.run(['wl-paste', *a], env=env, capture_output=True, timeout=10).stdout
    types = paste('-l').decode(errors='replace').split()
    text = next((t for t in TEXT if t in types), None)
    if 'x-kde-passwordManagerHint' in types or not (text or 'image/png' in types):
        return bool(types), None
    kind, data = (b't', paste('-n', '-t', text)) if text else (b'p', paste('-n', '-t', 'image/png'))
    return True, ((kind, data) if 0 < len(data) <= MAX else None)

def copy(env, kind, data):
    # wl-copy stays in the background to serve the data until something else is copied
    subprocess.run(['wl-copy', '-t', MIME[kind]], env=env, input=data, timeout=10, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

class Clipboard:
    """Plasma's clipboard and the Mac connected to it."""
    def __init__(self):
        self.lock = threading.RLock()
        self.env = None      # set while Plasma runs
        self.conn = None     # the Mac
        self.last = None, 0  # what just crossed, either way, and until when a report of it is not news: two copies within a moment
                             # are reported twice, with the newer one's contents, and the Mac may have copied something else
                             # since. No longer, so a later copy of the same thing counts (the Mac may hold a password by then)
        self.changed = None

    def start(self, env):
        """Plasma is up. What it holds now is about to be reported too, and isn't news either."""
        with self.lock:
            self.env = env
            some, clip = current(env)
            self.crossed(clip, 5)
            self.changed = time.monotonic() if some else None

    def crossed(self, clip, seconds=1):
        self.last = clip and digest(clip), time.monotonic() + seconds

    def report(self):
        """Something was copied, or the clipboard was emptied."""
        with self.lock:
            some, clip = current(self.env)
            if clip and digest(clip) == self.last[0] and time.monotonic() < self.last[1]:
                return
            self.crossed(clip)
            self.changed = time.monotonic() if some else None
            if clip and self.conn:
                self.send(*clip)

    def send(self, kind, data):
        try:
            self.conn.sendall(frame(kind, data))
        except OSError:
            self.conn = None  # serve() sees the end of the connection

    def put(self, kind, data):
        with self.lock:
            self.crossed((kind, data))
            self.changed = time.monotonic()
            copy(self.env, kind, data)
            self.crossed((kind, data))

    def attach(self, conn):
        with self.lock:
            if self.env is None:
                raise RuntimeError('Plasma is not running')
            sinkauth.ack(conn)
            self.conn = conn
            self.send(b'a', b'' if self.changed is None else str(int(time.monotonic() - self.changed)).encode())

    def detach(self, conn=None):
        """`conn` is gone, or (None) Plasma is: Gnomac reconnects when it is back."""
        with self.lock:
            if conn is None:
                self.env = None
                try:
                    self.conn and self.conn.shutdown(2)
                except OSError:
                    pass
            if conn is None or self.conn is conn:
                self.conn = None

def listening(run=f'/run/user/{os.getuid()}'):
    """Does a compositor answer on a socket of its own (wayland-0 is GNOME, or OrbStack's)? Asked every second while Plasma is closed, so
    without starting a process. The file alone says nothing: a killed KWin leaves it behind."""
    for path in glob.glob(f'{run}/wayland-[{0 if sinkauth.desktop() == "gnome" else 1}-9]*'):
        with socket.socket(socket.AF_UNIX) as s:
            if s.connect_ex(path) == 0:
                return True
    return False

def watch(board):
    while True:
        if not listening():
            time.sleep(1)
            continue
        try:
            env = sinkauth.wayland_env()
            board.start(env)
            # one line per change; the shell drops the data, current() picks the type. It ends with Plasma, and with
            # this service (KillMode=process leaves other children running)
            p = subprocess.Popen(['setpriv', '--pdeathsig', 'TERM', 'wl-paste', '--watch', 'sh', '-c', 'cat >/dev/null; echo'],
                                 env=env, stdout=subprocess.PIPE)
            while os.read(p.stdout.fileno(), 4096):
                while select.select([p.stdout], [], [], 0.05)[0] and os.read(p.stdout.fileno(), 4096):
                    pass  # several changes at once: only the newest
                try:
                    board.report()
                except subprocess.TimeoutExpired:  # the app that copied doesn't answer
                    print('clip-sink: a copy could not be read in time', flush=True)
            p.wait()
        except (RuntimeError, OSError, subprocess.TimeoutExpired):
            pass
        board.detach()
        time.sleep(1)

def read_exact(f, n):
    d = f.read(n)
    if len(d) != n:
        raise EOFError
    return d

def serve(board, conn):
    board.attach(conn)
    print('clip-sink: client connected', flush=True)
    f = conn.makefile('rb')
    try:
        while True:
            kind, n = struct.unpack('>cI', read_exact(f, 5))
            if kind not in MIME or n > MAX:
                raise ValueError('bad frame')
            board.put(kind, read_exact(f, n))
    except EOFError:
        pass
    finally:
        board.detach(conn)
        print('clip-sink: client gone', flush=True)

if __name__ == '__main__':
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    board = Clipboard()
    threading.Thread(target=watch, args=(board,), daemon=True).start()
    sinkauth.serve(int(sys.argv[1]), 'clip-sink', lambda conn: serve(board, conn))
