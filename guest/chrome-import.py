# Gnomac "Import from Mac Chrome", guest side. stdin: one JSON header line, then each file's bytes in order.
# Header: {"files": [[name, size], ...], "updates": {name: [[rowid, hex], ...]}} where updates are secrets already
# re-encrypted for Linux Chrome. Replaced files are kept as <name>.before-import. Prints nothing secret.
import json, os, sqlite3, subprocess, sys

if subprocess.run(["pgrep", "-xu", str(os.getuid()), "chrome"], capture_output=True).returncode == 0:
    sys.exit("Chrome is open in Linux: quit it there, then import again")
inp = sys.stdin.buffer
hdr = json.loads(inp.readline())
d = os.path.expanduser("~/.config/google-chrome/Default")
os.makedirs(d, mode=0o700, exist_ok=True)
tables = {"Cookies": ("cookies", "encrypted_value"), "Login Data": ("logins", "password_value")}
for name, size in hdr["files"]:
    data = inp.read(size)
    if len(data) != size:
        sys.exit(f"short read for {name}")
    p = os.path.join(d, name)
    tmp = p + ".gnomac-tmp"
    with open(os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "wb") as f:
        f.write(data)
    if name in tables:
        t, col = tables[name]
        c = sqlite3.connect(tmp)
        c.executemany(f"UPDATE {t} SET {col} = ? WHERE rowid = ?", [(bytes.fromhex(h), r) for r, h in hdr["updates"].get(name, [])])
        c.commit()
        c.close()
    # The first import keeps Linux Chrome's own files; later ones replace the previous import's (the backup stays).
    first = not os.path.exists(p + ".before-import")
    for ext in ("-journal", "-wal", "-shm", ""):
        if os.path.exists(p + ext):
            if first:
                os.replace(p + ext, p + ext + ".before-import")
            elif ext:
                os.remove(p + ext)  # a journal must not outlive its database
    os.replace(tmp, p)
print("ok")
