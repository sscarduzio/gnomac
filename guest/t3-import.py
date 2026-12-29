# Gnomac "Import from Mac T3", guest side. stdin: {"settings": {...}, "storage": {key: text}}.
# settings -> merged into ~/.t3/userdata/client-settings.json (old file kept as .before-import).
# storage -> T3 Code's own localStorage (origin t3code://app): T3 is started in the open desktop (hidden, on
# Electron's headless platform, it crashes) with a debug port on localhost only, the keys are set through the page, the
# page reloads so the app adopts them, and T3 closes.
import base64, glob, json, os, random, signal, socket, struct, subprocess, sys, time, urllib.request

if subprocess.run(["pgrep", "-xu", str(os.getuid()), "t3code"], capture_output=True).returncode == 0:
    sys.exit("T3 Code is open in Linux: quit it there, then import again")
data = json.load(sys.stdin)

d = os.path.expanduser("~/.t3/userdata"); p = os.path.join(d, "client-settings.json")
os.makedirs(d, exist_ok=True)
cur = json.load(open(p)) if os.path.exists(p) else {}
if os.path.exists(p) and not os.path.exists(p + ".before-import"):  # keep the pre-import file, not the last import
    os.replace(p, p + ".before-import")
cur.update(data["settings"])
json.dump(cur, open(p, "w"), indent=2)
if not data["storage"]:
    print("settings only"); sys.exit(0)

class WS:  # just enough WebSocket for the DevTools protocol on localhost
    def __init__(self, url):
        host, path = url[5:].split("/", 1)
        h, port = host.split(":")
        self.s = socket.create_connection((h, int(port)), timeout=30)
        key = base64.b64encode(os.urandom(16)).decode()
        self.s.sendall(f"GET /{path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                       f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
        buf = b""
        while b"\r\n\r\n" not in buf: buf += self._recv()
        if b" 101 " not in buf.split(b"\r\n")[0]: raise RuntimeError("DevTools handshake failed")
        self.rest, self.n = buf.split(b"\r\n\r\n", 1)[1], 0
    def _recv(self):
        b = self.s.recv(65536)
        if not b: raise ConnectionError("T3 Code closed the connection")  # else the loops here would never end
        return b
    def _read(self, k):
        while len(self.rest) < k: self.rest += self._recv()
        out, self.rest = self.rest[:k], self.rest[k:]; return out
    def call(self, method, **params):
        self.n += 1
        msg = json.dumps({"id": self.n, "method": method, "params": params}).encode()
        mask = os.urandom(4); hdr = bytes([0x81])
        L = len(msg)
        hdr += bytes([0x80 | L]) if L < 126 else (bytes([0xFE]) + struct.pack(">H", L) if L < 65536 else bytes([0xFF]) + struct.pack(">Q", L))
        self.s.sendall(hdr + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(msg)))
        while True:
            b0, b1 = self._read(2); L = b1 & 0x7F
            if L == 126: L = struct.unpack(">H", self._read(2))[0]
            elif L == 127: L = struct.unpack(">Q", self._read(8))[0]
            payload = self._read(L)
            if b0 & 0x0F != 1: continue
            r = json.loads(payload)
            if r.get("id") == self.n:
                if "error" in r: raise RuntimeError(r["error"].get("message"))
                return r.get("result", {})

app = (glob.glob(os.path.expanduser("~/Applications/t3code/*.AppImage")) or [None])[0]
if not app: sys.exit("T3 Code isn't installed in Linux: turn it on in Apps first")
port = random.randint(20000, 60000)
# In the desktop: with its display and buses, from its shell's environment. The Shell's own
# lacks the display it offers: the user's systemd has it.
pids = [subprocess.run(["pgrep", "-xu", str(os.getuid()), s], capture_output=True, text=True).stdout.split() for s in ("gnome-shell", "plasmashell")]
gnome, pid = bool(pids[0]), (pids[0] + pids[1] + [None])[0]
if not pid: sys.exit("Open the desktop first: T3 Code has to start there for a moment")
shell = dict(l.split("=", 1) for l in open(f"/proc/{pid}/environ").read().split("\0") if "=" in l)
if gnome: shell["WAYLAND_DISPLAY"] = next(l[16:] for l in subprocess.run(["systemctl", "--user", "show-environment"], capture_output=True, text=True).stdout.splitlines() if l.startswith("WAYLAND_DISPLAY="))
env = dict(os.environ, T3CODE_DISABLE_AUTO_UPDATE="1",
           **{k: shell[k] for k in ("WAYLAND_DISPLAY", "XDG_CURRENT_DESKTOP", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS") if k in shell})
signal.signal(signal.SIGTERM, lambda *_: sys.exit("stopped"))  # Gnomac's time limit: close T3 on the way out
env.pop("DISPLAY", None)  # as in its launcher
proc = subprocess.Popen([app, "--ozone-platform=wayland", f"--remote-debugging-port={port}", "--remote-debugging-address=127.0.0.1"],
                        env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
try:
    page = None
    for _ in range(90):
        time.sleep(1)
        if proc.poll() is not None: sys.exit("T3 Code closed right after it started. Is the desktop open? Then import again")
        try:
            targets = json.load(urllib.request.urlopen(f"http://127.0.0.1:{port}/json/list", timeout=2))
            page = next((t for t in targets if t.get("type") == "page" and t.get("url", "").startswith("t3code://app")), None)
            if page: break
        except OSError:
            pass
    if not page: sys.exit("T3 Code did not start within 90 s")
    ws = WS(page["webSocketDebuggerUrl"])
    blob = base64.b64encode(json.dumps(data["storage"]).encode()).decode()
    js = f'(()=>{{const d=JSON.parse(new TextDecoder().decode(Uint8Array.from(atob("{blob}"),c=>c.charCodeAt(0))));for(const k in d)localStorage.setItem(k,d[k]);return Object.keys(d).length}})()'
    for _ in range(30):  # the page is listed before it has loaded, and has no storage until then
        r = ws.call("Runtime.evaluate", expression=js, returnByValue=True)
        n = r["result"].get("value")
        if n is not None: break
        time.sleep(1)
    else: sys.exit("T3 Code did not take the saved items: " + r.get("exceptionDetails", {}).get("exception", {}).get("description", "no reason given")[:200])
    ws.call("Page.reload")
    time.sleep(4)  # the app re-reads the keys; its stores write them back as their own
    try: ws.call("Browser.close")
    except Exception: pass
    print(f"{n} stored")
finally:
    try: proc.wait(20)
    except subprocess.TimeoutExpired:
        os.killpg(proc.pid, 15); proc.wait(10)
