# Shared by the Mac bridges' guest services (key-sink, cam-sink, mic-sink). Their ports are reachable from every
# OrbStack machine and container, so a client must first send the token from ~/.config/gnomac/bridge.token (0600,
# created once; Gnomac reads it through `orbctl run`), as one line within 5 s. The service's handler answers
# "ok\n" (ack()) once it can take input: clients count as connected only after that. A newly authenticated
# client replaces the current one (a stale connection from a Mac app that went to sleep must not hold the slot).
# Wrong tokens are dropped without an answer.
import os, secrets, socket, threading

TOKEN_PATH = os.path.expanduser('~/.config/gnomac/bridge.token')


def token():
    os.makedirs(os.path.dirname(TOKEN_PATH), exist_ok=True)
    try:
        fd = os.open(TOKEN_PATH, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        os.write(fd, secrets.token_hex(16).encode())
        os.close(fd)
    except FileExistsError:
        pass
    with open(TOKEN_PATH) as f:
        return f.read().strip()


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
