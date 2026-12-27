//! New machines come from Fedora's official container image (registry.fedoraproject.org), not OrbStack's distro
//! catalog. Everything that depends on OrbStack's machine format lives here: the base pieces a machine needs to boot
//! (systemd, networkd on eth0, the default user with passwordless sudo, OrbStack's DNS and profile hooks), the
//! undocumented export layout (`_orbstack/v1/config.json` + `rootfs/`), `orbctl import`, and a self-check.
//! Existing machines are never rebuilt or upgraded here. Omarchy's are Arch Linux ARM from OrbStack's catalog, which has no releases.

use crate::orb::Orb;
use crate::provision::Desktop;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// The Fedora release new machines get. Bump only after a full e2e on the new release.
pub const FEDORA: &str = "45";
/// Releases Gnomac has been tested on: setup refuses others (a future Fedora 46 machine, for example).
pub const TESTED: &[&str] = &["44", "45"];

const BUILD: &str = r#"set -euo pipefail
U="$1"; ID="$2"
dnf install -y -q --setopt=install_weak_deps=False systemd systemd-networkd systemd-udev sudo shadow-utils passwd \
  util-linux iproute procps-ng dbus-broker hostname findutils which less glibc-langpack-en
dnf clean all -q
# OrbStack gives the machine eth0 and expects networkd + DHCP on it; DNS comes from its own resolv.conf
mkdir -p /etc/systemd/network
printf '[Match]\nName=eth0\n\n[Network]\nDHCP=ipv4\n\n[DHCPv4]\nUseDomains=true\nUseMTU=true\n\n[DHCP]\nClientIdentifier=mac\n' > /etc/systemd/network/eth0.network
systemctl enable -q systemd-networkd
for u in systemd-resolved systemd-firstboot systemd-homed-firstboot; do ln -sf /dev/null /etc/systemd/system/$u.service; done
# OrbStack's guest hooks (PATH for `open`, SSH agent forwarding), the same links its own images have
ln -sf /opt/orbstack-guest/etc/profile-early /etc/profile.d/000-orbstack.sh
ln -sf /opt/orbstack-guest/etc/profile-late /etc/profile.d/999-orbstack.sh
mkdir -p /etc/ssh/ssh_config.d && ln -sf /opt/orbstack-guest/etc/ssh_config /etc/ssh/ssh_config.d/10-orbstack.conf
# The Mac user, same uid, passwordless sudo (as in OrbStack's own machines)
getent group "$ID" >/dev/null || groupadd -g "$ID" "$U"
useradd -u "$ID" -g "$ID" -G wheel,adm,audio,video,input,render,dialout -m -s /bin/bash "$U" 2>/dev/null
groupadd -g 67278 orbstack && usermod -aG orbstack "$U"
echo "$U ALL=(ALL) NOPASSWD:ALL" > /etc/sudoers.d/orbstack && chmod 440 /etc/sudoers.d/orbstack
"#;

/// Runs after import, as root: docker exports resolv.conf as an empty file (it was a bind mount).
const FIXUP: &str = "ln -sf /run/orbstack/resolv.conf /etc/resolv.conf";

const CHECK: &str = r#"set -e
. /etc/os-release; echo "release ${VERSION_ID:-}"
sudo -n true && echo "sudo ok"
getent hosts "$HOST" >/dev/null && echo "dns ok"
systemctl is-active -q systemd-networkd && echo "network ok"
"#;

fn docker(o: &Orb) -> PathBuf {
    // OrbStack bundles the Docker CLI next to orbctl (Contents/MacOS/bin/orbctl -> Contents/MacOS/xbin/docker)
    o.bin.parent().and_then(|p| p.parent()).map(|p| p.join("xbin/docker")).unwrap_or_else(|| "docker".into())
}

use crate::orb::run_cmd as sh;

fn ulid_like() -> String {
    let mut b = [0u8; 26];
    let _ = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b));
    b.iter().map(|x| b"0123456789ABCDEFGHJKMNPQRSTVWXYZ"[(*x as usize) % 32] as char).collect()
}

pub fn config_json(name: &str, user: &str, uid: u32, gid: u32) -> String {
    serde_json::json!({
        "version": 1,
        "record": {
            "id": ulid_like(), "name": name,
            "image": {"distro": "fedora", "version": FEDORA, "arch": "arm64", "variant": "default"},
            "config": {"isolated": false, "forward_ssh_agent": true, "isolate_network": false, "default_username": user, "http_port": 0, "https_port": 0},
            "os_release": {"name": "Fedora Linux", "version_id": FEDORA, "pretty_name": format!("Fedora Linux {FEDORA} (Container Image)")},
            "builtin": false, "state": "stopped"
        },
        "host_uid": uid, "host_gid": gid, "source_fs": "btrfs", "subvolumes": []
    })
    .to_string()
}

/// Does `orbctl create --list` output offer `fedora:<version>`? e.g. "fedora: 42, 43, 45, 44 (default)".
pub fn catalog_has(list: &str, version: &str) -> bool {
    list.lines()
        .filter_map(|l| l.trim().strip_prefix("fedora:"))
        .flat_map(|v| v.split(','))
        .any(|v| v.split_whitespace().next().is_some_and(|v| v.split('/').any(|x| x == version)))
}

/// Where a new machine comes from: OrbStack's catalog when it has `FEDORA`, else Fedora's official image.
pub enum Source {
    Catalog,
    OfficialImage,
}

pub fn source(o: &Orb) -> Source {
    // GNOMAC_SOURCE=official forces the fallback (to test it while the catalog has the release)
    if std::env::var("GNOMAC_SOURCE").as_deref() == Ok("official") {
        return Source::OfficialImage;
    }
    match o.run(&["create", "--list"]) {
        Ok(list) if catalog_has(&list, FEDORA) => Source::Catalog,
        _ => Source::OfficialImage,
    }
}

/// Can Gnomac set this machine up for `desktop`? If not, why.
pub fn refuse(m: &crate::orb::Machine, desktop: Desktop) -> Result<(), String> {
    let (want, system) = (if desktop.on_fedora() { "fedora" } else { "archlinux" }, desktop.system());
    if m.distro != want {
        return Err(format!("machine '{}' exists but is {} {}, not {system}", m.name, m.distro, m.version));
    }
    if desktop.on_fedora() && !TESTED.contains(&m.version.as_str()) {
        return Err(format!("machine '{}' runs Fedora {}, which Gnomac hasn't been tested on yet (tested: {})", m.name, m.version, TESTED.join(", ")));
    }
    Ok(())
}

/// Create machine `name` on `FEDORA`: from OrbStack's catalog when it has that release, otherwise from Fedora's
/// official image (catalogs lag behind Fedora releases). Either way the machine must pass the self-check.
pub fn new_machine(o: &Orb, name: &str, desktop: Desktop, log: &mut dyn FnMut(&str)) -> Result<(), String> {
    if !desktop.on_fedora() {
        log("Creating Arch Linux from OrbStack's catalog");
        o.run(&["create", "arch", name])?;
        return self_check(o, name, "", "pkgs.omarchy.org", log);
    }
    match source(o) {
        Source::Catalog => {
            log(&format!("Creating Fedora {FEDORA} from OrbStack's catalog"));
            o.run(&["create", &format!("fedora:{FEDORA}"), name])?;
            self_check(o, name, &format!("release {FEDORA}"), FEDORA_HOST, log)
        }
        Source::OfficialImage => {
            log(&format!("OrbStack's catalog has no Fedora {FEDORA} yet: building it from Fedora's official image"));
            create(o, name, log)
        }
    }
}

const FEDORA_HOST: &str = "dl.fedoraproject.org";

/// `release`: what CHECK is to say of it; `host`: where its packages are.
fn self_check(o: &Orb, name: &str, release: &str, host: &str, log: &mut dyn FnMut(&str)) -> Result<(), String> {
    // networkd needs a few seconds after the first boot
    let mut got = String::new();
    for _ in 0..30 {
        got = o.script(name, &format!("HOST={host}\n{CHECK}"), &mut |_| {}).unwrap_or_default();
        if got.contains("network ok") && got.contains("dns ok") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    log(&format!("Self-check: {}", got.lines().collect::<Vec<_>>().join(", ")));
    if ["sudo ok", "dns ok", "network ok"].iter().all(|w| got.contains(w)) && got.contains(release) {
        Ok(())
    } else {
        Err(format!(
            "the new machine '{name}' is not usable ({}). It is left in place for inspection; delete it from the Machine page to retry.",
            got.trim().replace('\n', ", ")
        ))
    }
}

/// Build machine `name` from `registry.fedoraproject.org/fedora:FEDORA`, import it, check it boots usable.
fn create(o: &Orb, name: &str, log: &mut dyn FnMut(&str)) -> Result<(), String> {
    let d = docker(o);
    let img = format!("registry.fedoraproject.org/fedora:{FEDORA}");
    let ctr = format!("gnomac-build-{name}");
    let tmp = std::env::temp_dir().join(format!("gnomac-image-{name}"));
    let user = sh(Command::new("/usr/bin/id").arg("-un"), "id")?.trim().to_string();
    let uid: u32 = sh(Command::new("/usr/bin/id").arg("-u"), "id")?.trim().parse().map_err(|_| "uid")?;
    let gid: u32 = sh(Command::new("/usr/bin/id").arg("-g"), "id")?.trim().parse().map_err(|_| "gid")?;
    let cleanup = || {
        let _ = Command::new(&d).args(["rm", "-f", &ctr]).output();
        let _ = std::fs::remove_dir_all(&tmp);
    };
    cleanup();
    let r = (|| {
        log(&format!("Pulling Fedora {FEDORA} from registry.fedoraproject.org"));
        sh(Command::new(&d).args(["pull", "-q", "--platform", "linux/arm64", &img]), "docker pull")?;
        log("Adding systemd, networking and your user");
        let mut c = Command::new(&d)
            .args(["run", "-i", "--name", &ctr, "--platform", "linux/arm64", &img, "bash", "-s", "--", &user, &uid.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        std::io::Write::write_all(c.stdin.as_mut().unwrap(), BUILD.as_bytes()).map_err(|e| e.to_string())?;
        drop(c.stdin.take());
        let out = c.wait_with_output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!("building the base system failed: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("")));
        }
        log("Packing it in OrbStack's machine format");
        std::fs::create_dir_all(tmp.join("_orbstack/v1")).map_err(|e| e.to_string())?;
        std::fs::write(tmp.join("_orbstack/v1/config.json"), config_json(name, &user, uid, gid)).map_err(|e| e.to_string())?;
        let tar = tmp.join("machine.tar");
        // The config first (orbctl import looks for it at the start), then the export re-rooted under rootfs/
        // (hardlink targets too, symlink targets not).
        sh(
            Command::new("/usr/bin/tar")
                .env("COPYFILE_DISABLE", "1")
                .args(["-c", "-f"])
                .arg(&tar)
                .args(["--uid", "0", "--gid", "0", "--no-xattrs", "--no-mac-metadata", "-C"])
                .arg(&tmp)
                .arg("_orbstack"),
            "writing the machine config",
        )?;
        let mut export = Command::new(&d).args(["export", &ctr]).stdout(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
        let repack = sh(
            Command::new("/usr/bin/tar")
                .env("COPYFILE_DISABLE", "1")
                .args(["-r", "-f"])
                .arg(&tar)
                .args(["--exclude", ".dockerenv", "-s", ",^,rootfs/,S", "@-"])
                .stdin(export.stdout.take().unwrap()),
            "repacking the image",
        );
        // a short export makes a valid but truncated tar: its own exit status is the only sign
        let exported = export.wait().map_err(|e| e.to_string())?;
        repack?;
        if !exported.success() {
            return Err(format!("docker export failed ({exported})"));
        }
        // orbctl import reads .tar.zst only, and macOS has no zstd: the Fedora image does.
        let zst = tmp.join("machine.tar.zst");
        sh(
            Command::new(&d)
                .args(["run", "--rm", "-i", "--platform", "linux/arm64", &img, "zstd", "-q", "-T0", "-c"])
                .stdin(std::fs::File::open(&tar).map_err(|e| e.to_string())?)
                .stdout(std::fs::File::create(&zst).map_err(|e| e.to_string())?),
            "compressing the image",
        )?;
        log("Importing into OrbStack");
        sh(Command::new(&o.bin).args(["import", "-n", name]).arg(&zst), "orbctl import")?;
        o.run(&["start", name])?;
        sh(Command::new(&o.bin).args(["run", "-m", name, "-u", "root", "sh", "-c", FIXUP]), "post-import fix")?;
        self_check(o, name, &format!("release {FEDORA}"), FEDORA_HOST, log)
    })();
    cleanup();
    r
}

#[cfg(test)]
mod tests {
    #[test]
    fn piped_scripts_parse() {
        for s in [super::BUILD, super::CHECK, super::FIXUP] {
            assert!(crate::provision::bash_syntax_ok(s));
        }
    }

    #[test]
    fn config_has_what_orbstack_reads() {
        let v: serde_json::Value = serde_json::from_str(&super::config_json("m", "me", 501, 20)).unwrap();
        assert_eq!(v["version"], 1);
        assert_eq!(v["record"]["name"], "m");
        assert_eq!(v["record"]["image"]["version"], super::FEDORA);
        assert_eq!(v["record"]["config"]["default_username"], "me");
        assert_eq!(v["record"]["id"].as_str().unwrap().len(), 26);
        assert!(super::TESTED.contains(&super::FEDORA));
    }

    #[test]
    fn machines_of_another_system_are_refused() {
        use crate::provision::Desktop;
        let m = |distro: &str, version: &str| crate::orb::Machine { distro: distro.into(), version: version.into(), ..Default::default() };
        let ok = |distro, version, d| super::refuse(&m(distro, version), d).is_ok();
        assert!(ok("fedora", "45", Desktop::Gnome) && ok("fedora", "44", Desktop::Kde) && ok("archlinux", "current", Desktop::Omarchy));
        assert!(!ok("fedora", "46", Desktop::Gnome) && !ok("archlinux", "current", Desktop::Kde) && !ok("fedora", "45", Desktop::Omarchy));
    }

    #[test]
    fn catalog_selection() {
        let list = "alma: 8, 9, 10 (default)\nfedora: 42, 43, 45, 44 (default)\nubuntu: jammy/22.04, noble/24.04 (default)\n";
        assert!(super::catalog_has(list, "45"));
        assert!(super::catalog_has(list, "44"));
        assert!(!super::catalog_has(list, "46"));
        assert!(!super::catalog_has("fedora: 42, 43, 44 (default)", "45"), "catalog lagging: use the official image");
        assert!(!super::catalog_has("ubuntu: 45", "45"), "only the fedora line counts");
        assert!(!super::catalog_has("", "45"));
    }
}
