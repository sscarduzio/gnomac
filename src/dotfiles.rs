//! Optional importers for the Mac's command-line setup.
//! - SSH: Linux sees the Mac home at the same path, so ~/.ssh entries are linked, not copied (OrbStack links
//!   id_ed25519 the same way): one set of keys, always current. Sockets, backups and authorized_keys stay out.
//! - gh: the GitHub CLI's settings are copied, and its token (macOS Keychain "gh:github.com", read after macOS's own
//!   prompt) is handed to `gh auth login --with-token` in Linux over stdin.
use crate::orb::{Orb, SLOW};
use std::time::Duration;

const SSH: &str = include_str!("../guest/ssh-import.py");

/// Link the Mac's ~/.ssh entries into Linux's ~/.ssh. Returns e.g. "12 SSH files".
pub fn ssh(o: &Orb, machine: &str) -> Result<String, String> {
    let home = crate::app::mac_home();
    let n = o.python(machine, SSH, &[&home], b"", SLOW)?;
    Ok(format!("{} SSH files (linked to your Mac's ~/.ssh)", n.trim()))
}

const GH: &str = include_str!("../guest/gh-import.py");

/// GitHub CLI: settings plus the github.com login. Returns e.g. "GitHub CLI, signed in as octocat".
pub fn gh(o: &Orb, machine: &str) -> Result<String, String> {
    let token = match std::env::var("GNOMAC_GH_TOKEN") {
        Ok(t) => Ok(t.into_bytes()), // tests: a made-up one
        Err(_) => crate::chrome::keychain("gh:github.com"),
    }
    .map_err(|e| format!("GitHub CLI login: {e} (run `gh auth login` on the Mac first)"))?;
    let home = crate::app::mac_home();
    // ponytail: github.com only; GitHub Enterprise hosts sign in by hand
    let who = o.python(machine, GH, &[&home], &token, Duration::from_secs(300))?;
    Ok(format!("GitHub CLI, signed in as {}", who.trim()))
}
