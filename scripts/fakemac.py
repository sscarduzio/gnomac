"""Gnomac's place for the camera's and the microphone's helper (guest/mac-media.c), inside the machine: they dial in here instead of on
the Mac, and get made-up pictures and sound. The same lines as src/capture.swift's Hub, written again: the two must agree with the helper."""
import atexit, hashlib, hmac, os, secrets, socket, struct, subprocess, threading

PORT = 15610  # not Gnomac's own: OrbStack brings a machine's ports to the Mac too
W, H = 1280, 720
RED, GREEN, BLUE, WHITE = (63, 102, 240), (173, 42, 26), (32, 240, 118), (235, 128, 128)
UNITS = f'/run/user/{os.getuid()}/systemd/user'


def picture(colour):
    y, u, v = colour
    return bytes([y]) * (W * H) + bytes([u, v]) * (W * H // 4)


def frame(data, age=0):
    return struct.pack('<IIQ', len(data), 0, age) + data


def ctl(*a):
    subprocess.run(['systemctl', '--user', *a], capture_output=True)


def divert(on=True):
    """The helpers' units dial here, until divert(False)."""
    for u in 'mac-camera', 'mac-mic':
        d = f'{UNITS}/{u}.service.d'
        if on:
            os.makedirs(d, exist_ok=True)
            with open(f'{d}/fakemac.conf', 'w') as f:
                f.write(f'[Service]\nEnvironment=GNOMAC_MAC=127.0.0.1 GNOMAC_PORT={PORT}\n')
        elif os.path.exists(f'{d}/fakemac.conf'):
            os.remove(f'{d}/fakemac.conf')
    ctl('daemon-reload')
    ctl('try-restart', 'mac-camera', 'mac-mic')


class FakeMac:
    """handle(what, connection) runs in a thread for each helper that proved to know the token. `wrong`: this Mac doesn't know it."""
    def __init__(self, handle, wrong=False):
        self.handle, self.refused = handle, 0
        self.token = '0' * 32 if wrong else open(os.path.expanduser('~/.config/gnomac/bridge.token')).read().strip()
        self.srv = socket.create_server(('127.0.0.1', PORT))
        threading.Thread(target=self.run, daemon=True).start()
        divert()
        atexit.register(divert, False)

    def close(self):
        self.srv.shutdown(2)
        self.srv.close()

    def run(self):
        while True:
            try:
                c, _ = self.srv.accept()
            except OSError:
                return
            threading.Thread(target=self.greet, args=(c,), daemon=True).start()

    def greet(self, c):
        def line():
            b = b''
            while not b.endswith(b'\n'):
                d = c.recv(1)
                if not d:
                    raise OSError('hung up')
                b += d
            return b.decode().strip()
        try:
            c.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            c.settimeout(5)
            hello = line()
            what, machine, _ = hello.split(' ')
            assert machine == socket.gethostname()
            nonce = secrets.token_hex(16)

            def proof(who):
                return hmac.new(self.token.encode(), f'{who} {hello} {nonce}'.encode(), hashlib.sha256).hexdigest()
            c.sendall(f'{nonce} {proof("mac")}\n'.encode())
            assert hmac.compare_digest(line(), proof('linux'))
            c.settimeout(None)
        except (OSError, ValueError, AssertionError):
            self.refused += 1
            return c.close()
        try:
            self.handle(what, c)
        except OSError:
            pass
        c.close()
