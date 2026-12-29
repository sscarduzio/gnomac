#!/usr/bin/python3
# Run in the machine by `Import GitHub CLI`: stdin = {"token": the Mac gh's, "config": its config.yml or null}. Installs gh, gives it the
# config, signs it in. Prints the GitHub login.
import base64, json, os, shutil, subprocess, sys
# No keyring: outside the desktop's session gh would wait minutes for one, then write the token to its own file (only the user can read it) anyway
os.environ["DBUS_SESSION_BUS_ADDRESS"] = "disabled:"
mac = json.load(sys.stdin)
tok = mac["token"].strip()
if tok.startswith("go-keyring-base64:"):
    tok = base64.b64decode(tok.split(":", 1)[1]).decode()
if not shutil.which("gh"):
    install = ["dnf", "install", "-y", "-q", "gh"] if shutil.which("dnf") else ["pacman", "-S", "--noconfirm", "--needed", "github-cli"]
    r = subprocess.run(["sudo", "-n", *install], capture_output=True, text=True)
    if r.returncode: sys.exit("installing gh failed: " + r.stderr[-300:])
d = os.path.expanduser("~/.config/gh")
os.makedirs(d, exist_ok=True)
if mac["config"]:
    with open(os.path.join(d, "config.yml"), "w") as f: f.write(mac["config"])
r = subprocess.run(["gh", "auth", "login", "--hostname", "github.com", "--with-token", "--insecure-storage"], input=tok, capture_output=True, text=True)
if r.returncode: sys.exit("gh auth login failed: " + r.stderr[-300:])
subprocess.run(["gh", "auth", "setup-git"], capture_output=True)
r = subprocess.run(["gh", "api", "user", "-q", ".login"], capture_output=True, text=True)
if r.returncode or not r.stdout.strip(): sys.exit("gh is signed in, but GitHub did not say as whom: " + r.stderr[-300:])
print(r.stdout.strip())
