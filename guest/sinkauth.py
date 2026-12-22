# Shared by the Mac bridges' guest services (key-sink, clip-sink, cam-sink, mic-sink). Their ports are reachable from
# every OrbStack machine and container, so a client must first send the token from ~/.config/gnomac/bridge.token (0600,
# created once; Gnomac reads it through `orbctl run`), as one line within 5 s. The service's handler answers
# "ok\n" (ack()) once it can take input: clients count as connected only after that. A newly authenticated
# client replaces the current one (a stale connection from a Mac app that went to sleep must not hold the slot).
# Wrong tokens are dropped without an answer. Also here: what several sinks ask about the desktop.
import fcntl, os, re, secrets, select, socket, subprocess, threading, time

TOKEN_PATH = os.path.expanduser('~/.config/gnomac/bridge.token')


def token():
    """The machine's token, made by the first service that needs it (they start together: one at a time), and made
    again if the file is empty (a disk that was full): an empty token would let anyone in."""
    folder = os.path.dirname(TOKEN_PATH)
    os.makedirs(folder, exist_ok=True)
    with open(TOKEN_PATH + '.lock', 'w') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        try:
            with open(TOKEN_PATH) as f:
                t = f.read().strip()
        except FileNotFoundError:
            t = ''
        if not t:
            t, tmp = secrets.token_hex(16), TOKEN_PATH + '.new'
            with open(os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as f:
                f.write(t)
                f.flush()
                os.fsync(f.fileno())
            os.replace(tmp, TOKEN_PATH)
    return t


def desktop():
    """'gnome' or 'kde': the machine's marker, written by setup."""
    try:
        with open(os.path.expanduser('~/.config/gnomac/desktop')) as f:
            return f.read().strip() or 'gnome'
    except FileNotFoundError:
        return 'gnome'


def pid_of(name):
    """The user's process with this exact name, or None."""
    out = subprocess.run(['pgrep', '-xu', str(os.getuid()), name], capture_output=True, text=True).stdout.split()
    return int(out[0]) if out else None


def desktop_bus():
    """The open desktop's session bus: gnome-shell --devkit runs on one of its own, Plasma on the user's."""
    from gi.repository import Gio
    address = f'unix:path=/run/user/{os.getuid()}/bus'
    if desktop() == 'gnome':
        with open(f'/proc/{pid_of("gnome-shell")}/environ', errors='replace') as f:
            address = re.search(r'DBUS_SESSION_BUS_ADDRESS=([^\0]+)', f.read()).group(1)
    return Gio.DBusConnection.new_for_address_sync(
        address, Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION, None, None)


def plasma_env():
    """Environment for a Wayland client of the running Plasma session (its startup puts the socket's name in the user
    manager's environment)."""
    out = subprocess.run(['systemctl', '--user', 'show-environment'], capture_output=True, text=True).stdout
    m = re.search(r'^WAYLAND_DISPLAY=(\S+)$', out, re.M)
    if not m or not pid_of('plasmashell'):
        raise RuntimeError('Plasma is not running')
    return dict(os.environ, WAYLAND_DISPLAY=m.group(1), XDG_RUNTIME_DIR=f'/run/user/{os.getuid()}')


def in_use(node):
    """Does an app take what this PipeWire node offers (any link from its output ports)? None: the node isn't there."""
    there, cur = None, ''
    for line in subprocess.run(['pw-link', '-l', '-o'], capture_output=True, text=True, timeout=5).stdout.splitlines():
        if not line.startswith(' '):
            cur = line
            if cur.startswith(node + ':'):
                there = False
        elif '|->' in line and cur.startswith(node + ':'):
            return True
    return there


def watch(node, tell):
    """Calls tell(in use?) when links change, and never returns. `pw-link -m` rings when something changes, but it neither ends nor speaks up
    again when PipeWire restarts, so it is also looked at without: every 2 s in use, every 5 s idle. The node gone or no answer: the
    service is told "not in use" at once, so the Mac's camera or microphone goes off, and looks again a second later (a busy machine may miss
    one answer). Twice in a row, or any other error: it ends, and systemd starts it again, with a new node."""
    missed = False
    try:
        while True:
            bell, used = subprocess.Popen(['pw-link', '-m', '-l', '-o'], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL), False
            ended = False
            while not ended:
                if missed:
                    time.sleep(1)
                else:
                    ended = select.select([bell.stdout], [], [], 2 if used else 5)[0] and not os.read(bell.stdout.fileno(), 65536)
                try:
                    used, why = in_use(node), 'is gone'
                except subprocess.TimeoutExpired:
                    used, why = None, 'gave no answer'
                tell(bool(used))
                if used is None and missed:
                    raise RuntimeError(f'{node} {why}')
                missed = used is None
            bell.wait()
            time.sleep(.2)
    except Exception as e:
        print(f'{node}: {type(e).__name__}: {e}: starting again', flush=True)
    finally:
        os._exit(1)


def ack(conn):
    conn.sendall(b'ok\n')


def serve(port, name, handle):
    """Accept forever; run handle(conn) for each authenticated client, the previous one closed first."""
    tok, lock, cur = token(), threading.Lock(), [None]

    def client(c):
        try:
            c.settimeout(5)
            line = c.makefile('rb').readline(200).strip()
            if not secrets.compare_digest(line, tok.encode()):
                print(f'{name}: wrong token, connection dropped', flush=True)
                return c.close()
            c.settimeout(None)
            c.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        except OSError:
            return c.close()
        with lock:
            old, cur[0] = cur[0], c
        if old:
            print(f'{name}: new client replaces the previous one', flush=True)
            try:
                old.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
        try:
            handle(c)
        except Exception as e:  # GNOME restarting, a malformed line: drop this client, keep serving
            print(f'{name}: {type(e).__name__}: {e}', flush=True)
        finally:
            with lock:
                if cur[0] is c:
                    cur[0] = None
            c.close()

    srv = socket.create_server(('0.0.0.0', port), reuse_port=True)
    while True:
        c, _ = srv.accept()
        threading.Thread(target=client, args=(c,), daemon=True).start()
