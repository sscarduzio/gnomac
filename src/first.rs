//! A new machine from nothing: Fedora's own cloud image, checked, unpacked into Linux's disk, with an ssh key and a host key
//! made on this Mac. Only what macOS ships is used (curl, ssh-keygen, hdiutil). The machine's folder appears complete or not
//! at all: it is built beside its place, in `.new-<name>`, and renamed at the end. Nothing that exists is ever written to.
//! Omarchy has no such image without questions or a password for the disk: there Fedora starts once, for this alone, and installs
//! Omarchy from its own servers on a second disk, which becomes Linux's (guest/omarchy/make.sh).
use crate::provision::{Desktop, asset, shq};
use crate::vm::{DISK2, Machine, SLOW, Vm, human_bytes, run_cmd, write_json, writing};
use objc2_foundation::{NSNumber, NSString, NSURL, NSURLVolumeAvailableCapacityForImportantUsageKey};
use std::ffi::{CString, c_int, c_void};
use std::fs::{DirBuilder, File, Permissions};
use std::io::{ErrorKind, Read, Seek, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, FileExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The Fedora release new machines get. Bump it with `IMAGE`, and only after a full e2e on the new release.
pub const FEDORA: &str = "45";
/// Releases Gnomac has been tested on: setup refuses others (a future Fedora 46 machine, for example).
pub const TESTED: &[&str] = &["45"];
/// Linux's user.
const USER: &str = "t";
/// What Linux sees; on the Mac the disk takes only what is in use.
const DISK_SIZE: u64 = 100 << 30;

/// Linux's disk from Fedora's download. The choice of format is this line alone: `raw` or `qcow2`; delete the other one.
const MAKE_DISK: MakeDisk = raw;
type MakeDisk = fn(&Path, &Path, &AtomicBool) -> Result<(), String>;

/// A file to download, and what it has to be.
struct Image<'a> {
    /// tried in turn, each going on where the last one broke off
    sources: &'a [&'a str],
    path: &'a str,
    size: u64,
    sha256: &'a str,
    /// bytes that must be free on the Mac before anything is made
    room: u64,
}

/// To move to a new image: size and SHA256 are in Fedora-Cloud-<release>-aarch64-CHECKSUM, in the image's own folder. Check who
/// signed that file before copying them: `curl -O https://fedoraproject.org/fedora.gpg; gpgv --keyring ./fedora.gpg <CHECKSUM>`.
const IMAGE: Image = Image {
    // Fedora's mirrors, its own server, and where a release goes when it is no longer supported
    sources: &[
        "https://download.fedoraproject.org/pub/fedora/linux",
        "https://dl.fedoraproject.org/pub/fedora/linux",
        "https://archives.fedoraproject.org/pub/archive/fedora/linux",
    ],
    path: "releases/45/Cloud/aarch64/images/Fedora-Cloud-Base-Generic-45-1.4.aarch64.qcow2",
    size: 596_705_280,
    sha256: "1632acc8bc14d45b6c9596a0acc71b070d3748d1abdcf1a519be5c983bb0286c",
    // a disk with KDE takes 5 GB, the download 0.6 until it is unpacked; the rest is for the Mac to breathe
    room: 10_000_000_000,
};

/// What Omarchy needs beside Fedora's image: 3 GB of downloads, 11 GB on the disk, and Fedora's own 3 until it is thrown away.
const OMARCHY_ROOM: u64 = 25_000_000_000;

pub const CANCELLED: &str = "cancelled: nothing was kept";

/// Is Linux usable? cloud-init first: it makes the user and lets the disk grow.
const CHECK: &str = r#"cloud-init status --wait >/dev/null 2>&1 || true
. /etc/os-release; echo "release $ID ${VERSION_ID:-}"
sudo -n true && echo "sudo ok"
getent hosts example.com >/dev/null && echo "network ok"
[ "$(df -BG --output=size / | tail -1 | tr -dc 0-9)" -ge 90 ] && echo "disk ok"
true"#;

/// Can Gnomac set this machine up for `desktop`? If not, why.
pub fn refuse(m: &Machine, desktop: Desktop) -> Result<(), String> {
    let (want, system) = (if desktop.on_fedora() { "fedora" } else { "archlinux" }, desktop.system());
    if m.distro != want {
        return Err(format!("machine '{}' exists but is {}, not {system}", m.name, m.system()));
    }
    if desktop.on_fedora() && !TESTED.contains(&m.version.as_str()) {
        return Err(format!(
            "machine '{}' runs Fedora {}, which this version of Gnomac is not for (it is for Fedora {})",
            m.name,
            m.version,
            TESTED.join(", ")
        ));
    }
    Ok(())
}

/// Make machine `name`, start it and check that it is usable. The caller holds the setup lock of `name`. Setting `cancel`
/// stops it within a second or so and leaves nothing; once it is made and Linux starts, the machine is complete and stays.
pub fn new_machine(vm: &Vm, name: &str, desktop: Desktop, cancel: &AtomicBool, log: &mut dyn FnMut(&str)) -> Result<(), String> {
    make(vm, name, desktop, &IMAGE, MAKE_DISK, cancel, log)?;
    log("Starting Linux for the first time");
    vm.start(name)?;
    let got = vm.ask(name, CHECK)?;
    log(&format!("Self-check: {}", got.lines().collect::<Vec<_>>().join(", ")));
    let release = if desktop.on_fedora() { format!("release fedora {FEDORA}") } else { "release omarchy ".into() };
    let release = got.lines().any(|l| l.starts_with(&release));
    if release && ["sudo ok", "network ok", "disk ok"].iter().all(|w| got.lines().any(|l| l == *w)) {
        return Ok(());
    }
    Err(format!("the new machine '{name}' is not usable ({}). It is left in place for inspection; delete it to try again.", got.trim().replace('\n', ", ")))
}

/// Give up a machine that was asked for and never made, with what a killed setup may have left of it.
pub fn forget(vm: &Vm, name: &str) -> Result<(), String> {
    clear(vm, name)?;
    vm.forget(name)
}

/// The folder of a new machine that isn't complete, with the helper that may still run in it: gone.
fn clear(vm: &Vm, name: &str) -> Result<(), String> {
    if !crate::app::valid_machine_name(name) {
        return Err(format!("'{name}' can't be a machine's name"));
    }
    let new = vm.root.join(format!(".new-{name}"));
    Vm { root: new.clone(), ..vm.clone() }.kill(HELPER);
    std::fs::remove_dir_all(&new).or_else(|e| if e.kind() == ErrorKind::NotFound { Ok(()) } else { Err(format!("{}: {e}", new.display())) })
}

/// The machine's folder, complete, or an error and nothing.
fn make(vm: &Vm, name: &str, desktop: Desktop, image: &Image, disk: MakeDisk, cancel: &AtomicBool, log: &mut dyn FnMut(&str)) -> Result<(), String> {
    let root = &vm.root;
    let dir = free_place(root, name)?;
    let (free, need) = (room(root)?, if desktop.on_fedora() { image.room } else { image.room.max(OMARCHY_ROOM) });
    if free < need {
        return Err(format!("a new Linux needs {} of free space on this Mac, and there are {}", human_bytes(need), human_bytes(free)));
    }
    let new = root.join(format!(".new-{name}"));
    let private = |dir: &Path| DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(|e| format!("{}: {e}", dir.display()));
    private(root)?;
    clear(vm, name)?; // of a try that was killed
    let made = (|| {
        let work = new.join("work");
        private(&work)?;
        log("Making Linux's keys");
        seed(&new, &work, name)?;
        let file = work.join("fedora.qcow2");
        let what = if desktop.on_fedora() {
            format!("Fedora {FEDORA}")
        } else {
            log("Omarchy's installer is a small Fedora: it runs only for this and is deleted afterwards");
            "the installer".into()
        };
        download(image, &what, &file, cancel, log)?;
        log(if desktop.on_fedora() { "Unpacking Linux's disk" } else { "Unpacking the installer" });
        let about = |distro, version| serde_json::json!({"desktop": desktop.id(), "distro": distro, "version": version, "user": USER, "cpus": 0, "memory_mib": 0, "unfinished": true});
        let about = if desktop.on_fedora() {
            disk(&file, &new, cancel)?;
            about("fedora", FEDORA)
        } else {
            let helper = new.join(HELPER);
            private(&helper)?;
            disk(&file, &helper, cancel)?;
            let mut v = about("fedora", FEDORA);
            (v["name"], v["settings"]) = (format!("Installing {}", desktop.name()).into(), serde_json::json!({"clipboard": false}));
            write_json(&helper.join("machine.json"), &v)?;
            omarchy(&Vm { root: new.clone(), ..vm.clone() }, &new, cancel, log)?;
            std::fs::remove_dir_all(&helper).map_err(|e| e.to_string())?;
            about("archlinux", "")
        };
        go_on(cancel)?;
        // with the name and the settings it was asked for with, or got since
        let _one = writing();
        let mut about = about;
        for (k, v) in vm.saved(name)?.iter().filter_map(|v| v.as_object()).flatten() {
            about[k] = v.clone();
        }
        write_json(&new.join("machine.json"), &about)?;
        let done = || -> std::io::Result<()> {
            std::fs::remove_dir_all(&work)?;
            for f in std::fs::read_dir(&new)? {
                std::fs::set_permissions(f?.path(), Permissions::from_mode(0o600))?;
            }
            Ok(())
        };
        done().map_err(|e| format!("the new machine: {e}"))?;
        rename_new(&new, &dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        vm.forget(name) // it is made
    })();
    if made.is_err() {
        let _ = clear(vm, name);
    }
    made
}

/// The Fedora that installs Omarchy: a machine of its own, in the new one's folder. So short because the path of a socket in it may have 104 bytes.
const HELPER: &str = "i";

/// Linux's disk with Omarchy on it, in `new`. `vm` has the helper, whose keys, user and name the new Linux gets.
fn omarchy(vm: &Vm, new: &Path, cancel: &AtomicBool, log: &mut dyn FnMut(&str)) -> Result<(), String> {
    let (helper, failed) = (vm.root.join(HELPER), |e: std::io::Error| format!("the disk for Omarchy: {e}"));
    for f in ["key", "known_hosts", "seed.iso"] {
        std::fs::copy(new.join(f), helper.join(f)).map_err(failed)?;
    }
    std::fs::set_permissions(helper.join("key"), Permissions::from_mode(0o600)).map_err(failed)?;
    File::create_new(helper.join(DISK2)).and_then(|f| f.set_len(DISK_SIZE)).map_err(failed)?;
    let install = format!("OMARCHY_KEY={}\nALARM_KEY={}\n{}", shq(asset("omarchy/omarchy.asc")), shq(asset("omarchy/alarm.asc")), asset("omarchy/make.sh"));
    let done = AtomicBool::new(false);
    let r = std::thread::scope(|s| {
        // cancelled: its script ends with it. Nothing in there is worth a polite end
        s.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                if cancel.load(Ordering::Relaxed) {
                    vm.kill(HELPER);
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        });
        let r = (|| {
            log("Installing Omarchy: starting the installer");
            vm.start(HELPER)?;
            vm.script(HELPER, "cloud-init status --wait >/dev/null 2>&1 || true", &mut |_| {})?;
            log("Installing Omarchy from its servers (3 GB)");
            vm.script(HELPER, &format!("sudo -n bash -c {}", shq(&install)), &mut |l| match l.strip_prefix("GNOMAC_PROGRESS ") {
                Some(p) => {
                    let now = format!("Installing Omarchy: {p}%");
                    let _ = vm.tell(HELPER, &format!("say {now}"));
                    log(&now);
                }
                None => crate::app::log(l),
            })
            .map_err(|e| format!("Omarchy could not be installed ({e}). Check the internet connection and try again."))
        })();
        done.store(true, Ordering::Relaxed);
        r
    });
    if r.is_err() {
        // its folder goes: what it said last, for our log
        let said = std::fs::read(helper.join("win.log")).unwrap_or_default();
        String::from_utf8_lossy(&said).lines().rev().take(5).for_each(crate::app::log);
    }
    go_on(cancel).and(r)?;
    // Linux may be gone before ssh has its answer: what counts is that it ends
    let _ = vm.exec(HELPER, true, &["systemctl", "poweroff"], b"", SLOW);
    let end = std::time::Instant::now() + SLOW;
    while vm.running(HELPER)? {
        if std::time::Instant::now() > end {
            return Err("the installer of Omarchy does not end".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::fs::rename(helper.join(DISK2), new.join("disk.img")).map_err(failed)
}

fn go_on(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) { Err(CANCELLED.into()) } else { Ok(()) }
}

/// Where the machine goes, if nothing is there. A disk that isn't connected must not look like "no Linux yet".
fn free_place(root: &Path, name: &str) -> Result<PathBuf, String> {
    if !crate::app::valid_machine_name(name) {
        return Err(format!("'{name}' can't be a machine's name"));
    }
    let dir = root.join(name);
    for p in dir.ancestors() {
        if let (Ok(to), Err(e)) = (std::fs::read_link(p), std::fs::metadata(p)) {
            return Err(format!(
                "{} leads to {}, which can't be opened ({e}). If it is on another disk, connect it and try again. Nothing was changed.",
                p.display(),
                to.display()
            ));
        }
    }
    match std::fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(dir),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
        Ok(_) => {}
    }
    let there = dir.display();
    Err(if crate::vm::disk(&dir).is_ok() {
        format!("there is a Linux in {there} already. Nothing was changed.")
    } else if dir.join("key").exists() {
        format!("{there} has Linux's key but not its disk (disk.img or disk.qcow2): put the disk back, or move the folder away. Nothing was changed.")
    } else {
        format!("{there} exists already and is not a Linux: move it away. Nothing was changed.")
    })
}

/// Bytes free for a new machine in `root`, which may not exist yet.
fn room(root: &Path) -> Result<u64, String> {
    let there = root.ancestors().find(|p| p.is_dir()).unwrap_or(Path::new("/"));
    let path = CString::new(there.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let mut fs: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(path.as_ptr(), &mut fs) } != 0 {
        return Err(format!("{}: {}", there.display(), std::io::Error::last_os_error()));
    }
    // other formats have no holes (the disk would take its full size at once) or no copies that share blocks (snapshots)
    if !fs.f_fstypename.iter().map(|c| *c as u8).take_while(|c| *c != 0).eq(*b"apfs") {
        return Err(format!("{} is on a disk that isn't in Apple's APFS format, which Linux's disk needs", there.display()));
    }
    // macOS makes room by itself (local snapshots, files that are also in iCloud): Finder's number has that, statfs hasn't
    let mut value = None;
    let url = NSURL::fileURLWithPath(&NSString::from_str(&there.to_string_lossy()));
    let _ = unsafe { url.getResourceValue_forKey_error(&mut value, NSURLVolumeAvailableCapacityForImportantUsageKey) };
    let finder = value.and_then(|v| v.downcast::<NSNumber>().ok()).map_or(0, |n| n.as_u64());
    Ok(finder.max(fs.f_bavail * fs.f_bsize as u64))
}

/// Rename, unless something is there: std's rename would replace an empty folder.
fn rename_new(from: &Path, to: &Path) -> std::io::Result<()> {
    let (from, to) = (CString::new(from.as_os_str().as_bytes())?, CString::new(to.as_os_str().as_bytes())?);
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// key, key.pub, known_hosts and seed.iso, which gives Linux its user, name and host key at its first start. The host key is
/// made here so that it is known before Linux first answers; each machine has its own, and its own instance-id. Linux makes
/// its machine-id itself: Fedora's image has none.
fn seed(dir: &Path, work: &Path, name: &str) -> Result<(), String> {
    let read = |p: PathBuf| std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()));
    let write = |p: PathBuf, text: String| std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()));
    for (file, comment) in [(dir.join("key"), "gnomac"), (work.join("host"), name)] {
        run_cmd(Command::new("/usr/bin/ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-C", comment, "-f"]).arg(file), "ssh-keygen")?;
    }
    let (key, host) = (read(dir.join("key.pub"))?, read(work.join("host.pub"))?);
    // any port: it is another one at every start
    write(dir.join("known_hosts"), format!("[127.0.0.1]:* {}\n", host.split(' ').take(2).collect::<Vec<_>>().join(" ")))?;
    let id = run_cmd(&mut Command::new("/usr/bin/uuidgen"), "uuidgen")?;
    let files = work.join("seed");
    std::fs::create_dir(&files).map_err(|e| e.to_string())?;
    // JSON is YAML too, and needs no care with quotes and lines
    write(files.join("meta-data"), serde_json::json!({"instance-id": id.trim(), "local-hostname": name}).to_string())?;
    let user = serde_json::json!({
        "users": [{"name": USER, "sudo": "ALL=(ALL) NOPASSWD:ALL", "groups": ["wheel", "video", "render"], "shell": "/bin/bash",
            "ssh_authorized_keys": [key.trim()]}],
        "ssh_keys": {"ed25519_private": read(work.join("host"))?, "ed25519_public": host.trim()},
    });
    write(files.join("user-data"), format!("#cloud-config\n{user}\n"))?;
    let mut iso = Command::new("/usr/bin/hdiutil");
    iso.args(["makehybrid", "-iso", "-joliet", "-default-volume-name", "cidata", "-o"]).arg(dir.join("seed.iso")).arg(&files);
    run_cmd(&mut iso, "hdiutil").map(drop)
}

/// SHA-256, from macOS's own library.
#[repr(C)]
struct Sha([u32; 26]);

unsafe extern "C" {
    fn CC_SHA256_Init(c: *mut Sha) -> c_int;
    fn CC_SHA256_Update(c: *mut Sha, data: *const u8, len: u32) -> c_int;
    fn CC_SHA256_Final(out: *mut u8, c: *mut Sha) -> c_int;
}

impl Sha {
    fn new() -> Sha {
        let mut s = Sha([0; 26]);
        unsafe { CC_SHA256_Init(&mut s) };
        s
    }
    fn add(&mut self, data: &[u8]) {
        unsafe { CC_SHA256_Update(self, data.as_ptr(), data.len() as u32) };
    }
    fn hex(mut self) -> String {
        let mut out = [0; 32];
        unsafe { CC_SHA256_Final(out.as_mut_ptr(), &mut self) };
        out.iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// Download `image` to the new file `to` and check it. When the connection breaks it goes on where it was; it gives up after
/// five tries in a row that brought nothing new. curl writes to us, not to the file: it ends when we do.
/// `what`: its name for the user.
fn download(image: &Image, what: &str, to: &Path, cancel: &AtomicBool, log: &mut dyn FnMut(&str)) -> Result<(), String> {
    let mut file = File::create_new(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let (mut got, mut best, mut sha, mut shown) = (0, 0, Sha::new(), 0);
    let (mut tries, mut in_vain) = (0, 0);
    let mut buf = vec![0; 1 << 20];
    log(&format!("Downloading {what} ({})", human_bytes(image.size)));
    while got < image.size {
        let url = format!("{}/{}", image.sources[tries % image.sources.len()], image.path);
        // -q: nothing of the user's own curl settings. 30 s with hardly a byte counts as broken
        let mut curl = Command::new("/usr/bin/curl")
            .args(["-q", "-fsSL", "--proto-redir", "=https", "--connect-timeout", "20", "--speed-limit", "1000", "--speed-time", "30", "-C"])
            .args([&got.to_string(), &url])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("curl: {e}"))?;
        let mut out = curl.stdout.take().unwrap();
        let r: Result<(), String> = (|| {
            while got <= image.size {
                go_on(cancel)?;
                let mut fd = libc::pollfd { fd: out.as_raw_fd(), events: libc::POLLIN, revents: 0 };
                if unsafe { libc::poll(&mut fd, 1, 200) } <= 0 {
                    continue;
                }
                let n = out.read(&mut buf).map_err(|e| format!("curl: {e}"))?;
                if n == 0 {
                    return Ok(());
                }
                file.write_all(&buf[..n]).map_err(|e| format!("the download could not be saved: {e}"))?;
                sha.add(&buf[..n]);
                got += n as u64;
                let percent = got * 20 / image.size * 5;
                if percent > shown {
                    shown = percent;
                    log(&format!("Downloading {what}: {percent}%"));
                }
            }
            Err(WRONG.into()) // more than there should be
        })();
        if r.is_err() {
            let _ = curl.kill();
        }
        let ended = curl.wait_with_output().map_err(|e| format!("curl: {e}"))?;
        r?;
        if got >= image.size {
            break;
        }
        let why = String::from_utf8_lossy(&ended.stderr).trim().to_string();
        let why = if why.is_empty() { "the connection broke".into() } else { why };
        in_vain = if got > best { 0 } else { in_vain + 1 };
        best = best.max(got);
        tries += 1;
        if in_vain == 5 {
            return Err(format!("Downloading {what} failed ({why}). Check the internet connection and try again."));
        }
        log(&format!("The download broke off, trying again: {why}"));
        if ended.status.code() == Some(33) {
            // this server only sends whole files
            file.set_len(0).and_then(|_| file.rewind()).map_err(|e| e.to_string())?;
            (got, sha, shown) = (0, Sha::new(), 0);
        }
        for _ in 0..10 {
            go_on(cancel)?;
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    if got == image.size && sha.hex() == image.sha256 { Ok(()) } else { Err(WRONG.into()) }
}

const WRONG: &str = "what was downloaded is not what it should be (wrong checksum), so it was not used: try again";

// Fedora's file is a qcow2: tables of 64-bit big-endian numbers, two levels, one entry for each 64 KiB ("cluster") of the disk.
const CLUSTER: u64 = 1 << 16;
/// Entries in a table of the second level, which is one cluster itself.
const ENTRIES: u64 = CLUSTER / 8;
/// Where in the file, in an entry that isn't compressed.
const OFFSET: u64 = 0x00ff_ffff_ffff_fe00;
const COMPRESSED: u64 = 1 << 62;
/// The cluster reads as zeros, whatever is stored for it.
const ZERO: u64 = 1;

/// The parts of a qcow2's header we need: the size Linux sees, and the first-level table's length and place. Only what
/// Fedora's file is: version 3, 64 KiB clusters, zlib, nothing encrypted, no other file behind it.
fn header(f: &File) -> Result<(u64, u64, u64), String> {
    let mut h = [0; 80];
    f.read_exact_at(&mut h, 0).map_err(|e| format!("Fedora's disk: {e}"))?;
    let n32 = |at: usize| u32::from_be_bytes(h[at..at + 4].try_into().unwrap()) as u64;
    let n64 = |at: usize| u64::from_be_bytes(h[at..at + 8].try_into().unwrap());
    let (magic, version, backing, bits, crypt, incompatible) = (n32(0), n32(4), n64(8), n32(20), n32(32), n64(72));
    let (size, l1_len, l1_at) = (n64(24), n32(36), n64(40));
    if (magic, version, backing, bits, crypt, incompatible) != (0x514649fb, 3, 0, 16, 0, 0) || size > DISK_SIZE || l1_len > ENTRIES {
        return Err("Fedora's disk is of a kind Gnomac can't read".into());
    }
    Ok((size, l1_len, l1_at))
}

fn table(f: &File, at: u64, len: u64) -> std::io::Result<Vec<u64>> {
    let mut b = vec![0; len as usize * 8];
    f.read_exact_at(&mut b, at)?;
    Ok(b.as_chunks().0.iter().map(|c| u64::from_be_bytes(*c)).collect())
}

#[link(name = "compression")]
unsafe extern "C" {
    fn compression_decode_buffer(dst: *mut u8, dst_len: usize, src: *const u8, src_len: usize, scratch: *mut c_void, algorithm: c_int) -> usize;
}
/// Raw deflate, which is what qcow2 calls zlib.
const COMPRESSION_ZLIB: c_int = 0x205;

/// disk.img: Linux's disk as it is, with holes where nothing is stored.
#[allow(dead_code)] // until the speed test has decided: see MAKE_DISK
fn raw(from: &Path, dir: &Path, cancel: &AtomicBool) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("unpacking Linux's disk: {e}");
    let from = File::open(from).map_err(failed)?;
    let (size, l1_len, l1_at) = header(&from)?;
    let to = File::create_new(dir.join("disk.img")).map_err(failed)?;
    to.set_len(DISK_SIZE).map_err(failed)?;
    let (mut data, mut packed) = (vec![0; CLUSTER as usize], vec![0; CLUSTER as usize * 2]);
    for (i, l2) in table(&from, l1_at, l1_len).map_err(failed)?.into_iter().enumerate() {
        go_on(cancel)?;
        if l2 & OFFSET == 0 {
            continue;
        }
        for (j, entry) in table(&from, l2 & OFFSET, ENTRIES).map_err(failed)?.into_iter().enumerate() {
            let at = (i as u64 * ENTRIES + j as u64) * CLUSTER;
            if at >= size {
                break;
            }
            if entry & COMPRESSED != 0 {
                // bits 0-53: where, to the byte; 54-61: how many sectors of 512 follow the one it starts in
                let start = entry & ((1 << 54) - 1);
                let len = ((entry >> 54 & 0xff) + 1) * 512 - start % 512;
                let n = from.read_at(&mut packed[..len as usize], start).map_err(failed)?; // the last one may end with the file
                let n = unsafe { compression_decode_buffer(data.as_mut_ptr(), data.len(), packed.as_ptr(), n, std::ptr::null_mut(), COMPRESSION_ZLIB) };
                if n != data.len() {
                    return Err("unpacking Linux's disk: a part of Fedora's file is damaged".into());
                }
            } else if entry & ZERO != 0 || entry & OFFSET == 0 {
                continue;
            } else {
                from.read_exact_at(&mut data, entry & OFFSET).map_err(failed)?;
            }
            if data.iter().any(|b| *b != 0) {
                to.write_all_at(&data[..CLUSTER.min(size - at) as usize], at).map_err(failed)?;
            }
        }
    }
    to.sync_all().map_err(failed)
}

/// disk.qcow2: Fedora's file itself, made larger. The first-level table needs more entries for that, and has room for them:
/// it fills a cluster of its own, enough for 4 TiB.
#[allow(dead_code)] // until the speed test has decided: see MAKE_DISK
fn qcow2(from: &Path, dir: &Path, _: &AtomicBool) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("enlarging Linux's disk: {e}");
    let f = File::options().read(true).write(true).open(from).map_err(failed)?;
    let (_, l1_len, l1_at) = header(&f)?;
    let need = DISK_SIZE.div_ceil(ENTRIES * CLUSTER).max(l1_len);
    if l1_at % CLUSTER != 0 || table(&f, l1_at, need).map_err(failed)?[l1_len as usize..].iter().any(|e| *e != 0) {
        return Err("Fedora's disk can't be made larger".into());
    }
    f.write_all_at(&(need as u32).to_be_bytes(), 36).map_err(failed)?;
    f.write_all_at(&DISK_SIZE.to_be_bytes(), 24).map_err(failed)?;
    f.sync_all().and_then(|_| std::fs::rename(from, dir.join("disk.qcow2"))).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    static NO: AtomicBool = AtomicBool::new(false);
    const C: usize = CLUSTER as usize;

    unsafe extern "C" {
        fn compression_encode_buffer(dst: *mut u8, dst_len: usize, src: *const u8, src_len: usize, scratch: *mut c_void, algorithm: c_int) -> usize;
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gnomac-first-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn noise(seed: u32, len: usize) -> Vec<u8> {
        let mut x = seed;
        let mut next = || {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            (x >> 24) as u8
        };
        (0..len).map(|_| next()).collect()
    }

    /// A small qcow2 with every kind of cluster, and what Linux would read from it.
    fn small() -> (Vec<u8>, Vec<u8>) {
        let mut text = b"compressed, ".repeat(C / 12 + 1);
        text.truncate(C);
        let half = [noise(3, C / 2), vec![7; C / 2]].concat();
        let size = 9 * C + 512; // the last cluster is not whole
        let mut file = vec![0; 3 * C]; // header, first-level table, second-level table
        let mut want = vec![0; size];
        let mut entries = [0u64; 10]; // 0, 4, 7: nothing stored
        for (at, data) in [(1, &text), (2, &half), (9, &text)] {
            let mut packed = vec![0; 2 * C];
            let n = unsafe { compression_encode_buffer(packed.as_mut_ptr(), 2 * C, data.as_ptr(), C, std::ptr::null_mut(), COMPRESSION_ZLIB) };
            assert!(n > 0);
            // one after the other, each starting in the middle of a sector: what follows it there is not its own
            let start = file.len();
            file.extend(&packed[..n]);
            let sectors = (start + n - 1) / 512 - start / 512;
            entries[at] = COMPRESSED | (sectors as u64) << 54 | start as u64;
            let end = size.min((at + 1) * C);
            want[at * C..end].copy_from_slice(&data[..end - at * C]);
        }
        let used = file.len().next_multiple_of(C);
        file.resize(used, 0xee);
        let normal = noise(5, C);
        file.extend(&normal);
        want[3 * C..4 * C].copy_from_slice(&normal);
        entries[3] = 1 << 63 | used as u64;
        entries[5] = ZERO;
        entries[6] = 1 << 63 | used as u64 | ZERO; // reads as zeros although something is stored
        file.extend(vec![0; C]);
        entries[8] = 1 << 63 | (used + C) as u64; // stored zeros
        for (at, n) in [(0, 0x514649fb), (4, 3u32), (20, 16), (36, 1), (100, 112)] {
            file[at..at + 4].copy_from_slice(&n.to_be_bytes());
        }
        for (at, n) in [(24, size as u64), (40, CLUSTER), (C, (1 << 63) | (2 * CLUSTER))] {
            file[at..at + 8].copy_from_slice(&n.to_be_bytes());
        }
        for (i, e) in entries.iter().enumerate() {
            file[2 * C + i * 8..][..8].copy_from_slice(&e.to_be_bytes());
        }
        (file, want)
    }

    fn unpacked(dir: &Path, len: usize) -> Vec<u8> {
        let mut got = vec![0; len];
        File::open(dir.join("disk.img")).unwrap().read_exact_at(&mut got, 0).unwrap();
        got
    }

    #[test]
    fn unpacks_every_kind_of_cluster() {
        let dir = scratch("raw");
        let (file, want) = small();
        let from = dir.join("small.qcow2");
        std::fs::write(&from, &file).unwrap();
        raw(&from, &dir, &NO).unwrap();
        assert!(unpacked(&dir, want.len()) == want);
        let m = dir.join("disk.img").metadata().unwrap();
        assert_eq!(m.len(), DISK_SIZE);
        assert!(m.blocks() * 512 < 1 << 20, "holes stay holes: {} bytes used", m.blocks() * 512);
        assert!(raw(&from, &dir, &NO).is_err(), "never over an existing disk");
        // what it can't read is refused, not guessed
        for (at, what) in [(3, "magic"), (7, "version"), (15, "backing file"), (23, "cluster size"), (35, "encryption"), (79, "unknown feature")] {
            let mut bad = file.clone();
            bad[at] ^= 6;
            std::fs::write(&from, bad).unwrap();
            assert!(header(&File::open(&from).unwrap()).is_err(), "{what}");
        }
        let mut bad = file.clone();
        bad[3 * C..3 * C + 600].fill(0xff); // the first compressed cluster
        std::fs::write(&from, bad).unwrap();
        std::fs::remove_file(dir.join("disk.img")).unwrap();
        assert!(raw(&from, &dir, &NO).unwrap_err().contains("damaged"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_qcow2_grows_without_qemu() {
        let dir = scratch("qcow2");
        let (file, want) = small();
        let from = dir.join("small.qcow2");
        std::fs::write(&from, &file).unwrap();
        qcow2(&from, &dir, &NO).unwrap();
        let disk = dir.join("disk.qcow2");
        assert_eq!(header(&File::open(&disk).unwrap()).unwrap(), (DISK_SIZE, 200, CLUSTER));
        raw(&disk, &dir, &NO).unwrap();
        assert!(unpacked(&dir, want.len()) == want);
        let mut full = file;
        full[C + 8] = 1; // something else behind the table
        std::fs::write(&from, full).unwrap();
        assert!(qcow2(&from, &dir, &NO).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A server on this Mac. The first `breaks` answers end half way; `ranges`: it can go on in the middle of a file.
    fn serve(body: Vec<u8>, breaks: usize, ranges: bool) -> (String, Arc<AtomicUsize>) {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (url, asked) = (format!("http://{}", server.local_addr().unwrap()), Arc::new(AtomicUsize::new(0)));
        let count = asked.clone();
        std::thread::spawn(move || {
            for mut c in server.incoming().flatten() {
                let (mut request, mut b) = (vec![], [0; 1]);
                while !request.ends_with(b"\r\n\r\n") && c.read(&mut b).unwrap_or(0) == 1 {
                    request.push(b[0]);
                }
                let request = String::from_utf8_lossy(&request).to_lowercase();
                let from: usize = request.split("range: bytes=").nth(1).filter(|_| ranges).map_or(0, |r| r.split('-').next().unwrap().parse().unwrap());
                let rest = &body[from..];
                let head =
                    if from > 0 { format!("206 Partial Content\r\nContent-Range: bytes {from}-{}/{}", body.len() - 1, body.len()) } else { "200 OK".into() };
                let _ = write!(c, "HTTP/1.1 {head}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", rest.len());
                let n = count.fetch_add(1, Ordering::SeqCst);
                let _ = c.write_all(&rest[..if n < breaks { rest.len() / 2 } else { rest.len() }]);
            }
        });
        (url, asked)
    }

    fn sha(data: &[u8]) -> String {
        let mut s = Sha::new();
        s.add(data);
        s.hex()
    }

    #[test]
    fn a_broken_download_goes_on() {
        assert_eq!(sha(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let dir = scratch("download");
        let body = noise(1, 3_000_000);
        let sum = sha(&body);
        for (ranges, breaks, asks) in [(true, 0, 1), (true, 2, 3), (false, 1, 3)] {
            let (url, asked) = serve(body.clone(), breaks, ranges);
            let image = Image { sources: &[&url], path: "x", size: body.len() as u64, sha256: &sum, room: 0 };
            let (to, mut said) = (dir.join(format!("{ranges}{breaks}")), vec![]);
            download(&image, "Fedora 45", &to, &NO, &mut |l| said.push(l.to_string())).unwrap();
            assert!(std::fs::read(&to).unwrap() == body);
            assert_eq!(asked.load(Ordering::SeqCst), asks, "{said:?}"); // without ranges: broken, refused to go on, whole
            assert_eq!(said.last().unwrap(), "Downloading Fedora 45: 100%");
        }
        // too long and too short are wrong too
        let (url, _) = serve(body.clone(), 0, true);
        let image = Image { sources: &[&url], path: "x", size: body.len() as u64 - 1, sha256: &sum, room: 0 };
        assert_eq!(download(&image, "Fedora 45", &dir.join("long"), &NO, &mut |_| {}).unwrap_err(), WRONG);
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut n: Vec<String> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        n.sort();
        n
    }

    #[test]
    fn a_machine_is_complete_or_not_there() {
        let base = scratch("make");
        let root = base.join("machines");
        let vm = Vm { bin: "ssh".into(), engine: "x".into(), root: root.clone() };
        let (body, want) = small();
        let (sum, (url, _)) = (sha(&body), serve(body.clone(), 0, true));
        let sources = [url.as_str()];
        let image = || Image { sources: &sources, path: "x", size: body.len() as u64, sha256: &sum, room: 0 };
        let make = |name: &str, image: &Image, cancel: &AtomicBool| make(&vm, name, Desktop::Kde, image, raw, cancel, &mut |_| {});

        let e = make("m", &Image { room: u64::MAX, ..image() }, &NO).unwrap_err();
        assert!(e.contains("free space") && !root.exists(), "{e}");
        assert_eq!(make("m", &Image { sha256: "00", ..image() }, &NO).unwrap_err(), WRONG);
        assert_eq!(make("m", &image(), &AtomicBool::new(true)).unwrap_err(), CANCELLED);
        let half = AtomicBool::new(false); // in the middle of the download
        let mut log = |l: &str| half.store(l.ends_with('%'), Ordering::Relaxed);
        assert_eq!(super::make(&vm, "m", Desktop::Kde, &image(), raw, &half, &mut log).unwrap_err(), CANCELLED);
        assert!(make("../m", &image(), &NO).is_err());
        assert!(names(&root).is_empty(), "nothing is left");

        std::fs::create_dir_all(root.join(".new-m/work")).unwrap(); // of a try that was killed
        vm.ask_for("m", &serde_json::json!({"name": "Mine", "settings": {"dark": true}})).unwrap();
        assert_eq!(make("m", &image(), &AtomicBool::new(true)).unwrap_err(), CANCELLED);
        assert_eq!(names(&root), [".new-m.json"], "what was asked for stays until it is given up");
        make("m", &image(), &NO).unwrap();
        assert_eq!(names(&root), ["m"]);
        let saved = vm.saved("m").unwrap().unwrap();
        assert!(saved["name"] == "Mine" && saved["settings"]["dark"] == true && saved["unfinished"] == true && saved["user"] == USER);
        // given up: nothing stays, and nothing else goes
        std::fs::create_dir_all(root.join(".new-n/work")).unwrap();
        vm.ask_for("n", &serde_json::json!({})).unwrap();
        forget(&vm, "n").unwrap();
        assert!(names(&root) == ["m"] && forget(&vm, "../machines").is_err());
        let dir = root.join("m");
        assert_eq!(names(&dir), ["disk.img", "key", "key.pub", "known_hosts", "machine.json", "seed.iso"]);
        assert!(unpacked(&dir, want.len()) == want);
        let mode = |p: &Path| p.metadata().unwrap().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert!(names(&dir).iter().all(|f| mode(&dir.join(f)) == 0o600));
        let m = vm.machine("m").unwrap().unwrap();
        assert_eq!((m.system().as_str(), m.user.as_str(), m.running()), ("Fedora 45", USER, false));
        refuse(&m, Desktop::Kde).unwrap();
        // ssh finds the host key for any port, and seed.iso holds the same one
        let mut find = Command::new("/usr/bin/ssh-keygen");
        run_cmd(find.args(["-F", "[127.0.0.1]:2275", "-f"]).arg(dir.join("known_hosts")), "known_hosts").unwrap();
        let hosts = std::fs::read_to_string(dir.join("known_hosts")).unwrap();
        let iso = std::fs::read(dir.join("seed.iso")).unwrap();
        let holds = |text: &str| iso.windows(text.len()).any(|w| w == text.as_bytes());
        assert!(holds("#cloud-config\n{") && holds("instance-id") && holds(hosts.trim().rsplit(' ').next().unwrap()));
        assert!(holds(std::fs::read_to_string(dir.join("key.pub")).unwrap().trim()));

        // existing: a machine, a key without its disk, something else (even empty)
        let before = std::fs::read(dir.join("key")).unwrap();
        assert!(make("m", &image(), &NO).unwrap_err().contains("already"));
        std::fs::remove_file(dir.join("disk.img")).unwrap();
        assert!(make("m", &image(), &NO).unwrap_err().contains("not its disk"));
        assert_eq!(std::fs::read(dir.join("key")).unwrap(), before);
        std::fs::create_dir(root.join("empty")).unwrap();
        assert!(make("empty", &image(), &NO).unwrap_err().contains("not a Linux"));
        assert!(rename_new(&dir, &root.join("empty")).is_err(), "nor at the last moment");
        assert_eq!((names(&root), names(&root.join("empty")).len()), (vec!["empty".to_string(), "m".into()], 0));

        // links to a disk that isn't connected: the machine, and the folder of all machines
        std::os::unix::fs::symlink("/Volumes/not there/m", root.join("away")).unwrap();
        assert!(make("away", &image(), &NO).unwrap_err().contains("/Volumes/not there/m"));
        let link = base.join("link");
        std::os::unix::fs::symlink(base.join("gone"), &link).unwrap();
        let e = super::make(&Vm { root: link.join("machines"), ..vm.clone() }, "m", Desktop::Kde, &image(), raw, &NO, &mut |_| {}).unwrap_err();
        assert!(e.contains("connect it") && !base.join("gone").exists(), "{e}");
        assert_eq!(names(&base), ["link", "machines"]);
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn machines_of_another_system_are_refused() {
        let m = |distro: &str, version: &str| Machine { distro: distro.into(), version: version.into(), ..Default::default() };
        let ok = |distro, version, d| refuse(&m(distro, version), d).is_ok();
        assert!(ok("fedora", "45", Desktop::Gnome) && ok("fedora", "45", Desktop::Kde) && ok("archlinux", "", Desktop::Omarchy));
        assert!(
            !ok("fedora", "44", Desktop::Gnome)
                && !ok("fedora", "46", Desktop::Gnome)
                && !ok("archlinux", "", Desktop::Kde)
                && !ok("fedora", "45", Desktop::Omarchy)
        );
        assert!(TESTED.contains(&FEDORA) && IMAGE.path.contains(&format!("/{FEDORA}/")));
        assert!(crate::provision::bash_syntax_ok(CHECK));
    }

    /// The whole way with Fedora's own file, to a Linux that is left running; for a person to run:
    /// GNOMAC_DATA=<empty folder> GNOMAC_ENGINE=<start.sh> cargo test real_machine -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_machine() {
        assert!(std::env::var_os("GNOMAC_DATA").is_some(), "not in the user's own folder");
        new_machine(&crate::vm::require().unwrap(), "real", Desktop::Kde, &NO, &mut |l| println!("{l}")).unwrap();
    }
}
