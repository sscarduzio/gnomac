#!/usr/bin/python3
# Run in the machine by `Import SSH`; argv[1] = the Mac's home folder. stdin: one JSON line [[name, size], ...], then each file's bytes in
# order: the Mac's ~/.ssh, as src/dotfiles.rs chose. Copies them into ~/.ssh. What was there and differs is kept beside it; known_hosts gets
# the Mac's lines added. Prints the number of files.
import json, os, re, sys, time
mac, lin, inp = sys.argv[1].rstrip("/"), os.path.expanduser("~/.ssh"), sys.stdin.buffer


def config(text):
    """The Mac's home is not in Linux: its .ssh is this one. And Linux's ssh refuses to run over words only Apple's knows,
    unless told so first; of several such lines only the first counts."""
    text = re.sub(re.escape(mac) + r"(?=/\.ssh\b)", "~", text)
    more = re.findall(r"(?im)^\s*IgnoreUnknown[\s=]+(.+?)\s*$", text)
    first = "IgnoreUnknown " + ",".join(dict.fromkeys(["UseKeychain"] + [w for m in more for w in re.split(r"[,\s]+", m)])) + "\n"
    return first + text


def put(path, data):
    old = open(path, "rb").read() if os.path.isfile(path) else None
    if os.path.basename(path) == "known_hosts" and old:
        have = set(old.splitlines())
        data = old.rstrip(b"\n") + b"\n" + b"".join(line + b"\n" for line in data.splitlines() if line not in have)
    elif old not in (None, data):
        bak = path + ".before-import"  # never over an earlier one
        os.replace(path, bak if not os.path.exists(bak) else f"{bak}.{int(time.time())}")
    with open(os.open(path + ".new", os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "wb") as f:
        f.write(data)
    os.replace(path + ".new", path)


files = json.loads(inp.readline())
os.makedirs(lin, mode=0o700, exist_ok=True)
for name, size in files:
    data, path = inp.read(size), os.path.join(lin, name)
    if len(data) != size:
        sys.exit(f"short read for {name}")
    if name.startswith("conf"):  # config, config.d/..., conf.d/...
        data = config(data.decode(errors="surrogateescape")).encode(errors="surrogateescape")
    os.makedirs(os.path.dirname(path), mode=0o700, exist_ok=True)
    put(path, data)
print(len(files))
