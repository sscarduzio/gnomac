#!/usr/bin/python3
# Run in the machine by `Import GitHub CLI`: stdin = the Mac gh token, argv[1] = Mac home. Installs gh, copies its
# config, signs it in. Prints the GitHub login.
import base64, os, shutil, subprocess, sys
# No keyring: outside GNOME's session gh would wait minutes for one, then write the token to its own file (only the user can read it) anyway
os.environ["DBUS_SESSION_BUS_ADDRESS"] = "disabled:"
tok = sys.stdin.read().strip()
if tok.startswith("go-keyring-base64:"):
    tok = base64.b64decode(tok.split(":", 1)[1]).decode()
if not shutil.which("gh"):
    r = subprocess.run(["sudo", "-n", "dnf", "install", "-y", "-q", "gh"], capture_output=True, text=True)
    if r.returncode: sys.exit("installing gh failed: " + r.stderr[-300:])
mac = os.path.join(sys.argv[1], ".config/gh/config.yml"); d = os.path.expanduser("~/.config/gh")
os.makedirs(d, exist_ok=True)
if os.path.exists(mac): shutil.copy(mac, os.path.join(d, "config.yml"))
r = subprocess.run(["gh", "auth", "login", "--hostname", "github.com", "--with-token", "--insecure-storage"], input=tok, capture_output=True, text=True)
if r.returncode: sys.exit("gh auth login failed: " + r.stderr[-300:])
subprocess.run(["gh", "auth", "setup-git"], capture_output=True)
r = subprocess.run(["gh", "api", "user", "-q", ".login"], capture_output=True, text=True)
if r.returncode or not r.stdout.strip(): sys.exit("gh is signed in, but GitHub did not say as whom: " + r.stderr[-300:])
print(r.stdout.strip())
