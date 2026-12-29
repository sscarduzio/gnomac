//! Optional importers for the Mac's command-line setup. Linux doesn't see the Mac's home folder: everything goes over ssh, on stdin.
//! - SSH: ~/.ssh is copied, without sockets, backups and what lets others into the Mac (authorized_keys). Importing again brings
//!   what is new.
//! - gh: the GitHub CLI's settings and its token (macOS Keychain "gh:github.com", read after macOS's own prompt), which goes to
//!   `gh auth login --with-token` in Linux.
use crate::app::mac_home;
use crate::vm::{SLOW, Vm};
use std::path::{Path, PathBuf};
use std::time::Duration;

const SSH: &str = include_str!("../guest/ssh-import.py");
/// Not for Linux: its own authorized_keys is Gnomac's way in.
const NOT_SSH: &[&str] = &["authorized_keys", "agent", "environment", "rc"];

/// The files in `dir` and below, by their names from there; `at` is where we are. Links are followed.
fn ssh_files(dir: &Path, at: &str, out: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
    let failed = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let mut all: Vec<PathBuf> = std::fs::read_dir(dir).map_err(|e| failed(dir, e))?.flatten().map(|f| f.path()).collect();
    all.sort();
    for p in all {
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else { continue };
        let (path, Ok(kind)) = (format!("{at}{name}"), std::fs::metadata(&p)) else { continue }; // a link that leads nowhere
        if name.starts_with('.') || name.contains(".bak") || NOT_SSH.contains(&path.as_str()) {
            continue;
        }
        if kind.is_file() && kind.len() < 1 << 20 {
            out.push((path, std::fs::read(&p).map_err(|e| failed(&p, e))?));
        } else if kind.is_dir() && at.matches('/').count() < 5 {
            ssh_files(&p, &format!("{path}/"), out)?;
        }
    }
    Ok(())
}

/// Copy the Mac's ~/.ssh into Linux's. Returns e.g. "12 SSH files".
pub fn ssh(o: &Vm, machine: &str) -> Result<String, String> {
    let dir = PathBuf::from(mac_home()).join(".ssh");
    if !dir.is_dir() {
        return Err("this Mac has no ~/.ssh folder: nothing to copy".into());
    }
    let mut files = vec![];
    ssh_files(&dir, "", &mut files)?;
    let list: Vec<_> = files.iter().map(|(n, d)| (n, d.len())).collect();
    let input = files.iter().fold(format!("{}\n", serde_json::json!(list)).into_bytes(), |all, (_, d)| [all.as_slice(), d].concat());
    let n = o.python(machine, SSH, &[&mac_home()], &input, SLOW)?;
    Ok(format!("{} SSH files", n.trim()))
}

const GH: &str = include_str!("../guest/gh-import.py");

/// GitHub CLI: settings plus the github.com login. Returns e.g. "GitHub CLI, signed in as octocat".
pub fn gh(o: &Vm, machine: &str) -> Result<String, String> {
    let token = match std::env::var("GNOMAC_GH_TOKEN") {
        Ok(t) => Ok(t.into_bytes()), // tests: a made-up one
        Err(_) => crate::chrome::keychain("gh:github.com"),
    }
    .map_err(|e| format!("GitHub CLI login: {e} (run `gh auth login` on the Mac first)"))?;
    let config = std::fs::read_to_string(PathBuf::from(mac_home()).join(".config/gh/config.yml")).ok();
    let input = serde_json::json!({"token": String::from_utf8_lossy(&token), "config": config}).to_string();
    // ponytail: github.com only; GitHub Enterprise hosts sign in by hand
    let who = o.python(machine, GH, &[], input.as_bytes(), Duration::from_secs(300))?;
    Ok(format!("GitHub CLI, signed in as {}", who.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_of_ssh_goes_to_linux() {
        let d = std::env::temp_dir().join(format!("gnomac-ssh-{}", std::process::id()));
        std::fs::create_dir_all(d.join("config.d")).unwrap();
        for f in ["config", "id_x", "authorized_keys", "config.bak", ".DS_Store", "config.d/work"] {
            std::fs::write(d.join(f), f).unwrap();
        }
        std::os::unix::fs::symlink("/nowhere", d.join("gone")).unwrap();
        std::os::unix::fs::symlink(".", d.join("round")).unwrap(); // has an end
        let _socket = std::os::unix::net::UnixListener::bind(d.join("agent.sock"));
        let mut all = vec![];
        ssh_files(&d, "", &mut all).unwrap();
        let names: Vec<_> = all.iter().map(|f| f.0.as_str()).filter(|n| !n.starts_with("round/")).collect();
        assert_eq!(names, ["config", "config.d/work", "id_x"]);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
