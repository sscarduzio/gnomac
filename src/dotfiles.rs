//! Optional importers for the Mac's command-line setup.
//! - SSH: Linux sees the Mac home at the same path, so ~/.ssh entries are linked, not copied (OrbStack links
//!   id_ed25519 the same way): one set of keys, always current. Sockets, backups and authorized_keys stay out.
//! - gh: the GitHub CLI's settings are copied, and its token (macOS Keychain "gh:github.com", read after macOS's own
//!   prompt) is handed to `gh auth login --with-token` in Linux over stdin.
use crate::orb::Orb;

const SSH: &str = r#"
import os, sys
mac = os.path.join(sys.argv[1], ".ssh"); lin = os.path.expanduser("~/.ssh")
os.makedirs(lin, mode=0o700, exist_ok=True)
skip = {"authorized_keys", "agent", "environment", "rc"}
n = 0
for name in sorted(os.listdir(mac)):
    src, dst = os.path.join(mac, name), os.path.join(lin, name)
    if name in skip or ".bak" in name or name.startswith(".") or not (os.path.isfile(src) or os.path.isdir(src)):
        continue
    if os.path.islink(dst):
        os.remove(dst)
    elif os.path.exists(dst):
        os.replace(dst, dst + ".before-import")
    os.symlink(src, dst); n += 1
print(n)
"#;

/// Link the Mac's ~/.ssh entries into Linux's ~/.ssh. Returns e.g. "12 SSH files".
pub fn ssh(o: &Orb, machine: &str) -> Result<String, String> {
    let home = crate::app::mac_home();
    let n = o.python(machine, &format!("import sys; sys.argv = ['', {home:?}]\n{SSH}"), b"")?;
    Ok(format!("{} SSH files (linked to your Mac's ~/.ssh)", n.trim()))
}

const GH: &str = r#"
import base64, os, shutil, subprocess, sys
tok = sys.stdin.read().strip()
if tok.startswith("go-keyring-base64:"):
    tok = base64.b64decode(tok.split(":", 1)[1]).decode()
if not shutil.which("gh"):
    r = subprocess.run(["sudo", "-n", "dnf", "install", "-y", "-q", "gh"], capture_output=True, text=True)
    if r.returncode: sys.exit("installing gh failed: " + r.stderr[-300:])
mac = os.path.join(sys.argv[1], ".config/gh/config.yml"); d = os.path.expanduser("~/.config/gh")
os.makedirs(d, exist_ok=True)
if os.path.exists(mac): shutil.copy(mac, os.path.join(d, "config.yml"))
r = subprocess.run(["gh", "auth", "login", "--hostname", "github.com", "--with-token"], input=tok, capture_output=True, text=True)
if r.returncode: sys.exit("gh auth login failed: " + r.stderr[-300:])
subprocess.run(["gh", "auth", "setup-git"], capture_output=True)
print(subprocess.run(["gh", "api", "user", "-q", ".login"], capture_output=True, text=True).stdout.strip())
"#;

/// GitHub CLI: settings plus the github.com login. Returns e.g. "GitHub CLI, signed in as octocat".
pub fn gh(o: &Orb, machine: &str) -> Result<String, String> {
    let token = crate::chrome::keychain("gh:github.com").map_err(|e| format!("GitHub CLI login: {e} (run `gh auth login` on the Mac first)"))?;
    let home = crate::app::mac_home();
    // ponytail: github.com only; GitHub Enterprise hosts sign in by hand
    let who = o.python(machine, &format!("import sys; sys.argv = ['', {home:?}]\n{GH}"), &token)?;
    Ok(format!("GitHub CLI, signed in as {}", who.trim()))
}
