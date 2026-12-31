//! Linux machines on Gnomac's own engine. A machine is a folder in `machines_dir()`: Linux's disk, its ssh key, machine.json.
//! The engine (start.sh) runs it and holds the folder's `lock` meanwhile; everything inside Linux goes over ssh.
use crate::app::Config;
use crate::provision::Desktop;
use serde_json::Value;
use std::fs::{DirBuilder, File};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, FileExt, MetadataExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

/// GNOMAC_DATA: tests keep their machines apart from the user's.
pub fn machines_dir() -> PathBuf {
    let data = std::env::var_os("GNOMAC_DATA").map(PathBuf::from);
    data.unwrap_or_else(|| PathBuf::from(crate::app::mac_home()).join("Library/Application Support/Gnomac")).join("machines")
}

/// A second disk for Linux (/dev/vdc) in a machine's folder: what Omarchy is installed on, in the machine that does it (first.rs).
pub const DISK2: &str = "second.img";

/// This Mac's machines, or why there can be none. GNOMAC_ENGINE names another start.sh than the app's own, for a Gnomac
/// that isn't in an app (tests, `cargo run`).
pub fn require() -> Result<Vm, String> {
    let ours = || crate::app::bundle_path().map(|app| app.join("Contents/Resources/start.sh"));
    let engine = std::env::var_os("GNOMAC_ENGINE").map(PathBuf::from).or_else(ours).filter(|p| p.is_file());
    let engine = engine.ok_or("the part of Gnomac that runs Linux is missing (start.sh): install Gnomac again")?;
    Ok(Vm { engine, ..files() })
}

/// The same for what only reads and writes in the machines' folders: it needs no engine.
pub fn files() -> Vm {
    Vm { bin: "/usr/bin/ssh".into(), engine: PathBuf::new(), root: machines_dir() }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Machine {
    /// its folder, which stays; also what Linux is called
    pub name: String,
    /// what people call it
    pub called: String,
    pub desktop: Desktop,
    /// its folder is there. No: it was asked for, and setup hasn't made it yet (`Vm::ask_for`)
    pub made: bool,
    /// its first setup hasn't come to the end
    pub unfinished: bool,
    /// when Linux last started
    pub opened: Option<SystemTime>,
    /// why nothing is known of it
    pub problem: Option<String>,
    /// "running" or "stopped"
    pub state: String,
    pub distro: String,
    pub version: String,
    /// what the disk takes on the Mac
    pub disk_bytes: u64,
    /// what the Mac gets back without it: the disk, and what only its snapshots have
    pub space: u64,
    pub user: String,
}

impl Machine {
    pub fn running(&self) -> bool {
        self.state == "running"
    }
    /// "Fedora 45"; Arch has no releases
    pub fn system(&self) -> String {
        if self.distro == "archlinux" { "Arch Linux".into() } else { format!("Fedora {}", self.version) }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub name: String,
    pub created: String,
}

/// "2026-12-20 09:35 UTC"
fn utc(t: SystemTime) -> String {
    let secs = t.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs() as libc::time_t;
    let mut d: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::gmtime_r(&secs, &mut d) };
    format!("{}-{:02}-{:02} {:02}:{:02} UTC", d.tm_year + 1900, d.tm_mon + 1, d.tm_mday, d.tm_hour, d.tm_min)
}

/// Binary units, like the Resources page (GiB).
pub fn human_bytes(b: u64) -> String {
    const U: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let (mut v, mut i) = (b as f64, 0);
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{b} B") } else { format!("{v:.1} {}", U[i]) }
}

/// What a machine gets (0 = automatic). `disk_bytes`: the size Linux sees, not what it takes on the Mac.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Resources {
    pub cpu: u64,
    pub memory_mib: u64,
    pub disk_bytes: u64,
}

/// The Mac's processor cores and memory (MiB).
pub fn mac() -> (u64, u64) {
    let p = objc2_foundation::NSProcessInfo::processInfo();
    (p.processorCount() as u64, p.physicalMemory() >> 20)
}

impl Resources {
    /// With figures for what is automatic: all cores but one, and half of the memory, 16 GiB at most. The engine gets these, so what is shown is what Linux has.
    pub fn on(self, (cores, mib): (u64, u64)) -> Resources {
        let or = |v, auto| if v == 0 { auto } else { v };
        Resources { cpu: or(self.cpu, (cores - 1).max(1)), memory_mib: or(self.memory_mib, (mib / 2).min(16 << 10)), ..self }
    }
}

/// Together the machines may take so much memory that little is left for the Mac itself (in MiB).
pub fn short_of_memory(machines: u64, mac: u64) -> bool {
    machines + (4 << 10) > mac
}

/// The formats a disk can have; the first one there counts.
const FORMATS: [&str; 2] = ["qcow2", "img"];

/// `name`.qcow2 or `name`.img in `dir`, whichever is there.
fn image(dir: &Path, name: &str) -> Option<PathBuf> {
    FORMATS.iter().map(|f| dir.join(format!("{name}.{f}"))).find(|p| p.is_file())
}

/// Linux's disk in a machine's folder.
pub fn disk(dir: &Path) -> Result<PathBuf, String> {
    image(dir, "disk").ok_or_else(|| format!("there is no Linux disk in {}", dir.display()))
}

/// The bytes of a file that no copy of it shares: what deleting it brings.
fn own_bytes(file: &Path) -> u64 {
    let Ok(path) = std::ffi::CString::new(file.as_os_str().as_bytes()) else { return 0 };
    let mut want: libc::attrlist = unsafe { std::mem::zeroed() };
    (want.bitmapcount, want.forkattr) = (libc::ATTR_BIT_MAP_COUNT, libc::ATTR_CMNEXT_PRIVATESIZE);
    let mut got = [0u8; 12]; // the length of the answer, and the answer
    let r = unsafe { libc::getattrlist(path.as_ptr(), (&raw mut want).cast(), got.as_mut_ptr().cast(), got.len(), libc::FSOPT_ATTR_CMN_EXTENDED) };
    if r == 0 { u64::from_ne_bytes(got[4..].try_into().unwrap()) } else { 0 }
}

/// The size Linux sees: a raw disk's own; a qcow2 has it in its header (bytes 24 to 31).
fn disk_size(disk: &Path) -> std::io::Result<u64> {
    let f = File::open(disk)?;
    if disk.extension().is_some_and(|e| e == "img") {
        return Ok(f.metadata()?.len());
    }
    let mut b = [0; 8];
    f.read_exact_at(&mut b, 24)?;
    Ok(u64::from_be_bytes(b))
}

/// A copy that shares its blocks with the original (APFS; std's copy clones where it can). `to` is whole or not there.
fn clone(from: &Path, to: &Path) -> Result<(), String> {
    let new = to.with_file_name(format!(".{}.new", to.file_name().unwrap_or_default().to_string_lossy()));
    let _ = std::fs::remove_file(&new); // of a try that was interrupted
    std::fs::copy(from, &new)
        .and_then(|_| File::options().write(true).open(&new)?.set_modified(SystemTime::now())) // a clone has the original's
        .and_then(|_| std::fs::rename(&new, to))
        .map_err(|e| format!("copying the disk: {e}"))
}

/// Snapshot names are file names, and are typed in a terminal.
fn valid_snapshot_name(n: &str) -> bool {
    n.len() <= 100 && n.starts_with(|c: char| c.is_ascii_alphanumeric()) && n.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// Does a program hold the lock on this file? Only asks: taking it, even for a moment, could turn away an engine that starts.
fn locked(f: &File) -> std::io::Result<bool> {
    let mut l = libc::flock { l_start: 0, l_len: 0, l_pid: 0, l_type: libc::F_WRLCK as _, l_whence: libc::SEEK_SET as _ };
    match unsafe { libc::fcntl(f.as_raw_fd(), libc::F_GETLK, &mut l) } {
        -1 => Err(std::io::Error::last_os_error()),
        _ => Ok(l.l_type != libc::F_UNLCK as libc::c_short),
    }
}

/// ssh hands Linux's login shell one string, not arguments: each is quoted so that it arrives as it is. Backslashes stand
/// outside the quotes because fish, unlike bash and zsh, reads them inside.
fn quote(arg: &str) -> String {
    let inside: String = arg.chars().map(|c| if c == '\'' || c == '\\' { format!("'\\{c}'") } else { c.to_string() }).collect();
    format!("'{inside}'")
}

/// A command's stderr in one line.
pub fn error_text(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.is_empty() { "failed".into() } else { lines.join(" ") }
}

/// Why ssh didn't get through. It also grumbles when it can't share a connection, and then goes on without.
fn ssh_error(stderr: &str) -> String {
    if stderr.contains("Host key verification failed") {
        return "what answered is not this Linux (wrong host key), so nothing was sent to it".into();
    }
    error_text(&stderr.lines().filter(|l| !l.starts_with("ControlSocket ") && !l.starts_with("mux_client_")).collect::<Vec<_>>().join("\n"))
}

/// What a failed script said. Of a Python traceback only its last line, which says what went wrong; the rest is logged.
fn python_error(said: &str) -> String {
    if said.contains("Traceback (most recent call last)") {
        crate::app::log(said);
        return said.trim().lines().last().unwrap_or_default().to_string();
    }
    said.trim().to_string()
}

/// What `gnomac watch` says of a Linux that was killed, as a shell would.
pub const KILLED: i32 = 137;

/// How the engine ended (start.sh's exit codes).
fn engine_end(code: Option<i32>) -> String {
    match code {
        Some(0) => "Linux shut down".into(),
        Some(11) => "Linux is already running".into(),
        Some(12) => "Linux's disk or its key is missing".into(),
        Some(13) => {
            "Linux was not started: macOS did not close it off from your files, or it got no network. win.log and gv.log in the machine's folder say why".into()
        }
        c => format!(
            "Linux ended unexpectedly ({}): win.log in the machine's folder says why",
            c.filter(|c| *c != KILLED).map_or("killed".into(), |c| c.to_string())
        ),
    }
}

/// Limits for `Vm::peek`: a look inside, and a small action (closing the desktop, applying preferences).
pub const QUICK: Duration = Duration::from_secs(20);
pub const SLOW: Duration = Duration::from_secs(120);
const NO_ANSWER: &str = "no answer from machine";
/// `timeout` in Linux: it ended the program, or had to kill it.
const TIMED_OUT: [Option<i32>; 2] = [Some(124), Some(137)];
/// ssh itself failed, not what ran in Linux.
const SSH_FAILED: Option<i32> = Some(255);

/// Like `Command::output`, but the child is killed after `limit`.
pub fn output_within(cmd: &mut Command, limit: Duration) -> Result<Output, String> {
    output_fed(cmd, vec![], limit)
}

/// The same, with `input` on its stdin.
fn output_fed(cmd: &mut Command, input: Vec<u8>, limit: Duration) -> Result<Output, String> {
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let (out, err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let read = |mut r: Box<dyn std::io::Read + Send>| {
        std::thread::spawn(move || {
            let mut v = vec![];
            let _ = r.read_to_end(&mut v);
            v
        })
    };
    let (o, e) = (read(Box::new(out)), read(Box::new(err)));
    // on its own thread too; a child that ends without reading it all says why through its exit status
    let mut stdin = child.stdin.take().unwrap();
    std::thread::spawn(move || stdin.write_all(&input));
    let end = Instant::now() + limit;
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if Instant::now() > end {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("no answer within {} s", limit.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    Ok(Output { status, stdout: o.join().unwrap_or_default(), stderr: e.join().unwrap_or_default() })
}

/// stdout of a finished command, or "<what>: <its stderr>".
pub fn ok(out: Output, what: &str) -> Result<String, String> {
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!("{what}: {}", error_text(&err)))
    }
}

/// Run a command to completion (its own stdin/stdout settings kept): stdout, or "<what>: <its stderr>".
pub fn run_cmd(cmd: &mut Command, what: &str) -> Result<String, String> {
    ok(cmd.output().map_err(|e| format!("{what}: {e}"))?, what)
}

/// The machines in one folder, and the two programs that work with them.
#[derive(Clone, Debug)]
pub struct Vm {
    /// ssh
    pub bin: PathBuf,
    /// start.sh
    pub engine: PathBuf,
    /// each machine's folder is in here
    pub root: PathBuf,
}

/// Why Linux ended by itself, for the window to say, once: it crashed, or was killed.
/// (machine, why)
pub static ENDED: Mutex<Vec<(String, String)>> = Mutex::new(vec![]);

/// Held while a machine.json is changed, or a machine gets its folder: nobody writes what the other then loses.
pub fn writing() -> MutexGuard<'static, ()> {
    static WRITING: Mutex<()> = Mutex::new(());
    WRITING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Written whole or not at all.
pub fn write_json(file: &Path, v: &Value) -> Result<(), String> {
    let new = file.with_file_name(format!(".{}.{}", file.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    std::fs::write(&new, format!("{v:#}\n")).and_then(|_| std::fs::rename(&new, file)).map_err(|e| format!("settings not saved: {e}"))
}

pub fn read_json(file: &Path) -> Result<Option<Value>, String> {
    match std::fs::read_to_string(file) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        t => t.ok().and_then(|t| serde_json::from_str(&t).ok()).filter(Value::is_object).map(Some).ok_or_else(|| format!("{} can't be read", file.display())),
    }
}

impl Vm {
    /// The machine's folder, if there is such a machine. Everything that changes or deletes files starts here: a name can't
    /// lead out of `root`, nor can a link, and a folder without machine.json is not a machine.
    fn folder(&self, name: &str) -> Result<Option<PathBuf>, String> {
        if !crate::app::valid_machine_name(name) {
            return Err(format!("'{name}' can't be a machine's name"));
        }
        let dir = self.root.join(name);
        for (path, folder) in [(dir.clone(), true), (dir.join("machine.json"), false)] {
            match std::fs::symlink_metadata(&path) {
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(format!("{}: {e}", path.display())),
                Ok(m) if !(if folder { m.is_dir() } else { m.is_file() }) => return Err(format!("{} is not what belongs there: left alone", path.display())),
                Ok(_) => {}
            }
        }
        Ok(Some(dir))
    }

    /// The same for what needs one.
    pub fn dir(&self, name: &str) -> Result<PathBuf, String> {
        self.folder(name)?.ok_or_else(|| format!("there is no machine '{name}'"))
    }

    /// What is known of a machine that setup hasn't made yet, beside the place where its folder will be.
    fn draft(&self, name: &str) -> PathBuf {
        self.root.join(format!(".new-{name}.json"))
    }

    fn file(&self, name: &str) -> Result<PathBuf, String> {
        Ok(self.folder(name)?.map_or_else(|| self.draft(name), |dir| dir.join("machine.json")))
    }

    /// What is saved about a machine, made or only asked for. None: there is no such machine.
    pub fn saved(&self, name: &str) -> Result<Option<Value>, String> {
        read_json(&self.file(name)?)
    }

    pub fn change(&self, name: &str, change: impl FnOnce(&mut Value)) -> Result<(), String> {
        let _one = writing();
        let mut v = self.saved(name)?.ok_or_else(|| format!("there is no machine '{name}'"))?;
        change(&mut v);
        write_json(&self.file(name)?, &v)
    }

    /// Note down a new machine, for setup to make. Its name is taken from then on.
    pub fn ask_for(&self, name: &str, about: &Value) -> Result<(), String> {
        if self.folder(name)?.is_some() {
            return Err(format!("there is a machine '{name}' already"));
        }
        let failed = |e: std::io::Error| format!("{}: {e}", self.root.display());
        DirBuilder::new().recursive(true).mode(0o700).create(&self.root).map_err(failed)?;
        File::create_new(self.draft(name)).and_then(|mut f| f.write_all(format!("{about:#}\n").as_bytes())).map_err(failed)
    }

    /// The opposite, also once setup has made it.
    pub fn forget(&self, name: &str) -> Result<(), String> {
        self.folder(name)?; // a name that leads nowhere else
        std::fs::remove_file(self.draft(name)).or_else(|e| if e.kind() == ErrorKind::NotFound { Ok(()) } else { Err(e.to_string()) })
    }

    /// Can a new machine have this name? Not if anything at all is in its place.
    pub fn free(&self, name: &str) -> bool {
        [name.to_string(), format!(".new-{name}")].iter().all(|n| self.root.join(n).symlink_metadata().is_err()) && !self.draft(name).exists()
    }

    /// All of them, those that setup hasn't made yet too, those that aren't finished first, then the one used last. One that can't be read says why.
    pub fn machines(&self) -> Result<Vec<Machine>, String> {
        let names = match std::fs::read_dir(&self.root) {
            // a link to a disk that isn't connected is not "no machines"
            Err(e) if e.kind() == ErrorKind::NotFound && self.root.ancestors().all(|p| p.symlink_metadata().is_err() || p.exists()) => return Ok(vec![]),
            r => r.map_err(|e| format!("{}: {e}", self.root.display()))?.flatten().filter_map(|e| e.file_name().into_string().ok()),
        };
        let mut names: Vec<String> = names
            .map(|n| n.strip_prefix(".new-").and_then(|n| n.strip_suffix(".json")).map(String::from).unwrap_or(n))
            .filter(|n| crate::app::valid_machine_name(n))
            .collect();
        names.sort();
        names.dedup();
        let broken = |n: &String, e| Machine { name: n.clone(), called: n.clone(), made: true, problem: Some(e), ..Default::default() };
        let mut all: Vec<Machine> = names.iter().filter_map(|n| self.look(n).unwrap_or_else(|e| Some(broken(n, e)))).collect();
        all.sort_by_key(|m| (!m.unfinished, std::cmp::Reverse(m.opened), m.called.to_lowercase()));
        Ok(all)
    }

    /// A machine that is there.
    pub fn machine(&self, name: &str) -> Result<Option<Machine>, String> {
        Ok(self.look(name)?.filter(|m| m.made))
    }

    fn look(&self, name: &str) -> Result<Option<Machine>, String> {
        let Some(v) = self.saved(name)? else { return Ok(None) };
        let dir = self.folder(name)?;
        let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        let disk = dir.as_deref().and_then(|d| disk(d).ok()?.metadata().ok()).map_or(0, |m| m.blocks() * 512);
        let kept = dir.iter().flat_map(|d| std::fs::read_dir(d.join("snapshots"))).flatten().flatten().map(|f| own_bytes(&f.path())).sum::<u64>();
        let c = Config::saved_in(name, &v);
        Ok(Some(Machine {
            name: name.into(),
            called: c.name,
            desktop: c.desktop,
            made: dir.is_some(),
            unfinished: dir.is_none() || v["unfinished"] == true,
            opened: dir.as_ref().and_then(|d| d.join("pid").metadata().ok()?.modified().ok()), // written at each start
            problem: None,
            state: if self.running(name)? { "running" } else { "stopped" }.into(),
            distro: s("distro"),
            version: s("version"),
            disk_bytes: disk,
            space: disk + kept,
            user: s("user"),
        }))
    }

    /// Is Linux running right now?
    pub fn running(&self, machine: &str) -> Result<bool, String> {
        let Some(dir) = self.folder(machine)? else { return Ok(false) };
        match File::open(dir.join("lock")) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false), // never started
            f => f.and_then(|f| locked(&f)).map_err(|e| format!("is '{machine}' running? {e}")),
        }
    }

    /// The machine's folder with Linux off, and no engine can start it while the second is kept.
    fn off(&self, machine: &str) -> Result<(PathBuf, Off), String> {
        let dir = self.dir(machine)?;
        let lock = File::options().create(true).append(true).open(dir.join("lock")).map_err(|e| e.to_string())?;
        lock.try_lock().map_err(|_| format!("Linux is running in '{machine}': shut it down first"))?;
        Ok((dir, Off(lock)))
    }

    fn spawn(&self, dir: &Path, full: bool) -> Result<Child, String> {
        let log = File::create(dir.join("start.log")).map_err(|e| e.to_string())?;
        let r = resources(dir)?.on(mac());
        let mut cmd = Command::new(&self.engine);
        cmd.env("QUIET", "1"); // no dialogs of its own: we say what went wrong
        cmd.env("CPUS", r.cpu.to_string()).env("RAM", r.memory_mib.to_string());
        cmd.env_remove("FULL").envs(full.then_some(("FULL", "1")));
        let c = Config::saved_in(&machine_of(dir), &settings(dir)?);
        if std::env::var_os("TITLE").is_none() {
            cmd.env("TITLE", &c.name); // the window's; a test has its own
        }
        cmd.env("DESKTOP", c.desktop.id()); // the sign on its icon
        for (k, on) in [("CLIPBOARD", c.clipboard), ("CAMERA", c.camera), ("MIC", c.mic), ("CMD_CAPTURE", c.cmd_capture), ("OPTION_SUPER", c.option_super)] {
            cmd.env(k, if on { "1" } else { "0" });
        }
        cmd.env_remove("DISK2").envs(Some(dir.join(DISK2)).filter(|d| d.exists()).map(|d| ("DISK2", d)));
        cmd.arg(dir).stdin(Stdio::null()).stdout(log.try_clone().map_err(|e| e.to_string())?).stderr(log);
        let child = cmd.spawn().map_err(|e| format!("{}: {e}", self.engine.display()))?;
        // the engine becomes the window's process
        std::fs::write(dir.join("pid"), child.id().to_string()).map_err(|e| e.to_string())?;
        Ok(child)
    }

    /// The process of the running machine's window.
    pub fn pid(&self, machine: &str) -> Option<i32> {
        self.running(machine).ok().filter(|r| *r)?;
        std::fs::read_to_string(self.root.join(machine).join("pid")).ok()?.trim().parse().ok()
    }

    /// End the machine's engine at once, as a power cut would. Only for one that nobody uses (first.rs).
    pub fn kill(&self, machine: &str) {
        if let Some(pid) = self.pid(machine) {
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
    }

    /// One line to the machine's window: "close", "full", "say TEXT", "camera 1", "mic 0".
    pub fn tell(&self, machine: &str, line: &str) -> Result<(), String> {
        let ctl = self.dir(machine)?.join("ctl");
        // a pipe: without O_NONBLOCK this would wait for a window that isn't there
        let said = File::options().write(true).custom_flags(libc::O_NONBLOCK).open(ctl).and_then(|mut f| f.write_all(format!("{line}\n").as_bytes()));
        said.map_err(|e| format!("the window of '{machine}' does not answer: {e}"))
    }

    /// Run Linux until it is off, and start it again whenever it asks for a restart. How it ended; None: killed.
    pub fn watch(&self, machine: &str, full: bool) -> Result<Option<i32>, String> {
        let dir = self.dir(machine)?;
        let mut short = 0;
        loop {
            let start = Instant::now();
            let mut engine = self.spawn(&dir, full)?;
            let code = engine.wait().map_err(|e| e.to_string())?.code();
            if code != Some(11) {
                self.end_leftovers(machine, &dir, engine.id()); // at 11 the lock is another window's
            }
            short = if start.elapsed() < Duration::from_secs(10) { short + 1 } else { 0 };
            match code {
                Some(10) if short < 5 => {} // nobody restarts a Linux five times within seconds: it goes round in circles
                code => {
                    crate::app::log(&format!("'{machine}': {}", engine_end(code)));
                    return Ok(code);
                }
            }
        }
    }

    /// The window is gone. What it started holds the lock too and ends with it; if a program in Linux took the engine over, perhaps not.
    fn end_leftovers(&self, machine: &str, dir: &Path, old: u32) {
        let ours = || std::fs::read_to_string(dir.join("pid")).is_ok_and(|p| p == old.to_string());
        for n in 0..30 {
            if !self.running(machine).unwrap_or(false) {
                return;
            }
            if n > 5 {
                let held = Command::new("/usr/sbin/lsof")
                    .args(["-t", "-a", "-c", if cfg!(test) { "sleep" } else { "/^(win|virgl_rend|ssh)/" }])
                    .arg(dir.join("lock"))
                    .output();
                // someone may have started Linux meanwhile: that one's pid is written before it can have the lock
                if !ours() {
                    return;
                }
                for p in held.iter().flat_map(|o| std::str::from_utf8(&o.stdout).unwrap_or("").lines()).filter_map(|p| p.parse().ok()) {
                    unsafe { libc::kill(p, libc::SIGKILL) };
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Start Linux and wait until it answers. A process of its own watches it and ends with it: Linux can restart even when
    /// this one is gone, as `gnomac open` is.
    pub fn start(&self, machine: &str) -> Result<(), String> {
        self.start_in(machine, false)
    }

    /// `full`: the window starts in full screen, which brings it to the front.
    pub fn start_in(&self, machine: &str, full: bool) -> Result<(), String> {
        let dir = self.dir(machine)?;
        let (tx, ended) = std::sync::mpsc::channel();
        if !self.running(machine)? {
            let mut watch = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
            watch.args(["watch", machine]).args(full.then_some("full"));
            // Ctrl-C in the terminal where `gnomac start` ran is not for Linux
            watch.process_group(0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            let (vm, name) = (self.clone(), machine.to_string());
            let installs = dir.join(DISK2).exists();
            std::thread::spawn(move || {
                // the tests' own program can't watch; and the one that installs Omarchy is in no folder `watch` knows, nor does it restart
                let code = if cfg!(test) || installs { vm.watch(&name, full).ok().flatten() } else { watch.status().ok().and_then(|s| s.code()) };
                // the one that installs Omarchy says itself what went wrong (first.rs)
                if !matches!(code, Some(0 | 11)) && !installs {
                    ENDED.lock().unwrap().push((name, engine_end(code)));
                }
                let _ = tx.send(code);
            });
        }
        let end = Instant::now() + SLOW;
        let mut why = String::new();
        while Instant::now() < end {
            match ended.try_recv() {
                Ok(Some(11)) | Err(_) => {} // someone else was faster: wait for theirs
                Ok(code) => return Err(engine_end(code)),
            }
            match self.exec(machine, false, &["true"], b"", Duration::from_secs(5)) {
                Ok(_) => return Ok(()),
                Err(e) => why = e,
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        Err(format!("Linux does not answer: {why}"))
    }

    /// Shut Linux down as closing its window does: programs ask about unsaved work first, and the user may say no.
    pub fn stop(&self, machine: &str) -> Result<(), String> {
        if !self.running(machine)? {
            return Ok(());
        }
        self.tell(machine, "close")?;
        let (start, mut asked) = (Instant::now(), false);
        while start.elapsed() < SLOW {
            if !self.running(machine)? {
                return Ok(());
            }
            // programs close within seconds. Still there, and Linux isn't shutting down: one has a question
            if !asked && start.elapsed() > Duration::from_secs(12) {
                asked = true;
                let state = self.script_within(machine, "systemctl is-system-running || true", Some(Duration::from_secs(5)), &mut |_| {});
                if state.is_ok_and(|s| !s.contains("stopping")) {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Err("Linux is still open: a program there asks about unsaved work, or something is still being installed. Once no program is left and the installation is finished, Linux shuts down".into())
    }

    pub fn resources(&self, machine: &str) -> Result<Resources, String> {
        resources(&self.dir(machine)?)
    }

    /// Takes effect at the machine's next start. The disk can only grow (0: stays as it is), with Linux off; Linux takes the
    /// new space when it starts.
    pub fn set_resources(&self, machine: &str, r: Resources) -> Result<(), String> {
        let now = self.resources(machine)?.disk_bytes;
        if r.disk_bytes != 0 && r.disk_bytes != now {
            let (dir, _off) = self.off(machine)?;
            let disk = disk(&dir)?;
            if r.disk_bytes < now {
                return Err(format!("the disk has {} and can't be made smaller", human_bytes(now)));
            }
            // ponytail: a qcow2 needs larger tables to grow, which only qemu-img can do; not in the app
            if disk.extension().is_none_or(|e| e != "img") {
                return Err("this disk's size can't be changed".into());
            }
            File::options().write(true).open(disk).and_then(|f| f.set_len(r.disk_bytes)).map_err(|e| format!("the disk did not grow: {e}"))?;
        }
        self.change(machine, |v| (v["cpus"], v["memory_mib"]) = (r.cpu.into(), r.memory_mib.into()))
    }

    /// Oldest first.
    pub fn snapshots(&self, machine: &str) -> Result<Vec<Snapshot>, String> {
        let files = match std::fs::read_dir(self.dir(machine)?.join("snapshots")) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
            r => r.map_err(|e| format!("snapshots: {e}"))?,
        };
        let mut all: Vec<(SystemTime, String)> = files
            .flatten()
            .filter(|f| f.path().extension().is_some_and(|e| FORMATS.iter().any(|x| e == *x)))
            .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path().file_stem()?.to_str()?.to_string())))
            .filter(|(_, n)| valid_snapshot_name(n))
            .collect();
        all.sort();
        Ok(all.into_iter().map(|(t, name)| Snapshot { name, created: utc(t) }).collect())
    }

    /// Keep the disk as it is now under `name` (None: the time), with Linux off. Takes no space until one of them changes.
    /// Returns the name.
    pub fn snapshot(&self, machine: &str, name: Option<&str>) -> Result<String, String> {
        let (dir, _off) = self.off(machine)?;
        keep(&dir, name.unwrap_or(&crate::app::stamp()))
    }

    /// Put a snapshot back, with Linux off. The disk as it was is kept as a snapshot of its own, whose name this returns.
    pub fn restore(&self, machine: &str, snapshot: &str) -> Result<String, String> {
        let (dir, _off) = self.off(machine)?;
        let from = snapshot_file(&dir, snapshot)?;
        let old = disk(&dir)?;
        let base = format!("before-restore-{}", crate::app::stamp());
        let names = (1..).map(|i| if i == 1 { base.clone() } else { format!("{base}-{i}") });
        let kept = keep(&dir, &names.into_iter().find(|n| image(&dir.join("snapshots"), n).is_none()).unwrap())?;
        let new = dir.join("disk").with_extension(from.extension().unwrap_or_default());
        clone(&from, &new)?;
        if old != new {
            std::fs::remove_file(&old).map_err(|e| e.to_string())?; // the other format; `kept` has it
        }
        Ok(kept)
    }

    pub fn delete_snapshot(&self, machine: &str, snapshot: &str) -> Result<(), String> {
        std::fs::remove_file(snapshot_file(&self.dir(machine)?, snapshot)?).map_err(|e| e.to_string())
    }

    /// Delete a machine with its disk and snapshots, with Linux off.
    pub fn delete(&self, machine: &str) -> Result<(), String> {
        let (dir, _off) = self.off(machine)?;
        // out of sight first: half a machine is none
        let gone = self.root.join(format!(".deleted-{machine}-{}", crate::app::stamp()));
        std::fs::rename(&dir, &gone).and_then(|_| std::fs::remove_dir_all(&gone)).map_err(|e| format!("deleting '{machine}': {e}"))
    }

    /// ssh to the running machine: add options, or the command as one string (see `quote`). It works in the machine's folder,
    /// so paths are short and need no quoting. The host key in known_hosts must be there for any port: "[127.0.0.1]:* ssh-…".
    pub fn ssh(&self, machine: &str) -> Result<Command, String> {
        let dir = self.dir(machine)?;
        if !self.running(machine)? {
            return Err(format!("machine '{machine}' is not running"));
        }
        let port: u16 = std::fs::read_to_string(dir.join("port")).ok().and_then(|p| p.trim().parse().ok()).ok_or("Linux is still starting")?;
        let user = settings(&dir)?["user"].as_str().unwrap_or_default().to_string();
        let mut cmd = Command::new(&self.bin);
        // -F: nothing of the user's own ssh settings; IdentityAgent: nor of their keys
        cmd.current_dir(&dir).args(["-F", "/dev/null", "-T", "-i", "key", "-p", &port.to_string(), "-l", &user]);
        for o in [
            "UserKnownHostsFile=known_hosts",
            "GlobalKnownHostsFile=/dev/null",
            "StrictHostKeyChecking=yes",
            "BatchMode=yes",
            "IdentitiesOnly=yes",
            "IdentityAgent=none",
            "ConnectTimeout=5",
            // two minutes without a sign of life: given up, also by what has no limit of its own
            "ServerAliveInterval=30",
            "ServerAliveCountMax=4",
            "ControlMaster=auto",
            "ControlPersist=60",
        ] {
            cmd.args(["-o", o]);
        }
        // One login for all commands. In the user's own temporary folder: a socket's path may have 104 bytes, of which ssh
        // needs 17 for itself, and machine folders are too deep
        let mut h = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&dir, &mut h);
        let sock = std::env::temp_dir().join(format!("gn-{:x}-{port}", std::hash::Hasher::finish(&h)));
        let sock = Some(sock.display().to_string()).filter(|s| s.len() < 86 && !s.contains([' ', '%', '"']));
        cmd.arg("-o").arg(format!("ControlPath={}", sock.as_deref().unwrap_or("none"))).arg("127.0.0.1");
        Ok(cmd)
    }

    /// Run a program in Linux with `input` on its stdin (secrets stay off the command line), as root or as the user, and end
    /// it there after `limit`. Its output, however it ended; an error when Linux couldn't be asked or it wasn't done in time.
    pub fn exec(&self, machine: &str, root: bool, args: &[&str], input: &[u8], limit: Duration) -> Result<Output, String> {
        let secs = limit.as_secs_f64().to_string();
        let sudo: &[&str] = if root { &["sudo", "-n"] } else { &[] };
        let mut cmd = self.ssh(machine)?;
        // ended inside Linux (a killed ssh leaves it running there); the Mac's own limit is for a Linux that hangs
        cmd.arg(command(&[sudo, &["timeout", "-k", "10", &secs], args].concat()));
        let late = || format!("it was not done within {secs} s and was stopped: try again");
        let out = output_fed(&mut cmd, input.to_vec(), limit + Duration::from_secs(20)).map_err(|_| late())?;
        match out.status.code() {
            c if TIMED_OUT.contains(&c) => Err(late()),
            SSH_FAILED => Err(format!("{NO_ANSWER} '{machine}': {}", ssh_error(&String::from_utf8_lossy(&out.stderr)))),
            _ => Ok(out),
        }
    }

    /// Run a Python script in the machine with `input` on its stdin (secrets stay off the command line).
    /// Returns its stdout; an error carries its output.
    /// `args` become sys.argv[1..].
    pub fn python(&self, machine: &str, code: &str, args: &[&str], input: &[u8], limit: Duration) -> Result<String, String> {
        let out = self.exec(machine, false, &[&["python3", "-c", code][..], args].concat(), input, limit)?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
        }
        let all = [out.stdout, out.stderr].concat();
        Err(python_error(&String::from_utf8_lossy(&all)))
    }

    /// Run a script in the machine for `limit` at most.
    pub fn peek(&self, machine: &str, script: &str, limit: Duration) -> Result<String, String> {
        self.script_within(machine, script, Some(limit), &mut |_| {})
    }

    /// Run a bash script inside the running machine as its user. Lines of stdout and stderr stream to `log`; stdout is also
    /// returned (the guest's stderr is merged into it). The script is wrapped in `{ }` so bash parses all of it before
    /// running anything, and its commands get /dev/null as stdin (otherwise a child reading stdin would eat the rest of the
    /// script).
    pub fn script(&self, machine: &str, script: &str, log: &mut dyn FnMut(&str)) -> Result<String, String> {
        self.script_within(machine, script, None, log)
    }

    pub fn script_within(&self, machine: &str, script: &str, limit: Option<Duration>, log: &mut dyn FnMut(&str)) -> Result<String, String> {
        let secs = limit.unwrap_or_default().as_secs_f64().to_string();
        // the limit counts in Linux too: a killed ssh leaves the script running there
        let within: &[&str] = if limit.is_some() { &["timeout", "-k", "10", &secs] } else { &[] };
        let mut child = self
            .ssh(machine)?
            .arg(command(&[within, &["bash", "-s"]].concat()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("ssh: {e}"))?;
        let wrapped = format!("{{\nexec 2>&1\n{script}\n}} </dev/null\n");
        // Each pipe on its own thread: none can fill up and block another, and a hung one can't hold up the deadline.
        // A child that dies before reading its script reports that through its exit status and stderr.
        let mut stdin = child.stdin.take().unwrap();
        std::thread::spawn(move || stdin.write_all(wrapped.as_bytes()));
        let err = child.stderr.take().unwrap();
        let errs = std::thread::spawn(move || std::io::read_to_string(err).unwrap_or_default());
        let (tx, lines) = std::sync::mpsc::channel();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        std::thread::spawn(move || stdout.lines().map_while(Result::ok).try_for_each(|l| tx.send(l)));
        let end = limit.map(|l| Instant::now() + l);
        let late = || format!("{NO_ANSWER} '{machine}' within {} s", limit.unwrap_or_default().as_secs());
        let mut out = String::new();
        loop {
            let line = match end {
                None => lines.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(t) => lines.recv_timeout(t.saturating_duration_since(Instant::now())),
            };
            match line {
                Ok(l) => {
                    log(&l);
                    out.push_str(&l);
                    out.push('\n');
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(late());
                }
            }
        }
        let errs = errs.join().unwrap_or_default();
        errs.lines().for_each(log);
        match child.wait().map_err(|e| e.to_string())?.code() {
            Some(0) => Ok(out),
            SSH_FAILED => Err(format!("{NO_ANSWER} '{machine}': {}", ssh_error(&errs))),
            c if limit.is_some() && TIMED_OUT.contains(&c) => Err(late()),
            // bash itself: it could not read the script
            _ if out.trim().is_empty() && !errs.trim().is_empty() => Err(ssh_error(&errs)),
            _ => Err(out.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("script failed").to_string()),
        }
    }

    /// A script that is quick by nature: a machine that doesn't answer is an error, not a wait without end.
    pub fn ask(&self, machine: &str, script: &str) -> Result<String, String> {
        self.script_within(machine, script, Some(SLOW), &mut |_| {})
    }

    /// Does the script exit 0? An error when the machine doesn't answer.
    pub fn check(&self, machine: &str, script: &str) -> Result<bool, String> {
        self.ssh(machine)?; // it runs
        match self.ask(machine, script) {
            Err(e) if e.starts_with(NO_ANSWER) => Err(e),
            r => Ok(r.is_ok()),
        }
    }
}

/// The lock of a machine that is off.
struct Off(File);

impl Drop for Off {
    fn drop(&mut self) {
        // closing isn't enough: a program being started by another thread may still have a copy of the file for a moment
        let _ = self.0.unlock();
    }
}

/// Arguments as the one string ssh takes.
fn command(args: &[&str]) -> String {
    args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ")
}

fn resources(dir: &Path) -> Result<Resources, String> {
    let v = settings(dir)?;
    let n = |k: &str| v[k].as_u64().unwrap_or(0);
    Ok(Resources { cpu: n("cpus"), memory_mib: n("memory_mib"), disk_bytes: disk(dir).ok().and_then(|d| disk_size(&d).ok()).unwrap_or(0) })
}

/// machine.json
fn settings(dir: &Path) -> Result<Value, String> {
    read_json(&dir.join("machine.json"))?.ok_or_else(|| format!("there is no machine in {}", dir.display()))
}

/// The machine whose folder this is
fn machine_of(dir: &Path) -> String {
    dir.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn snapshot_file(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let there = Some(name).filter(|n| valid_snapshot_name(n)).and_then(|n| image(&dir.join("snapshots"), n));
    there.ok_or_else(|| format!("there is no snapshot '{name}'"))
}

/// The disk as snapshot `name`; Linux must be off.
fn keep(dir: &Path, name: &str) -> Result<String, String> {
    if !valid_snapshot_name(name) {
        return Err(format!("'{name}' can't be a snapshot's name: letters, digits, dot, dash and underscore, please"));
    }
    let (all, disk) = (dir.join("snapshots"), disk(dir)?);
    if image(&all, name).is_some() {
        return Err(format!("there is a snapshot '{name}' already"));
    }
    std::fs::create_dir_all(&all).map_err(|e| e.to_string())?;
    clone(&disk, &all.join(format!("{name}.{}", disk.extension().unwrap_or_default().to_string_lossy())))?;
    Ok(name.into())
}

/// A machine "m" in a folder of its own (`root`), and a stand-in ssh; `body` is what Linux does with a command, which it
/// finds in "${!#}", as one string.
#[cfg(test)]
pub fn fake_vm(name: &str, state: &str, body: &str) -> Vm {
    use std::os::unix::fs::PermissionsExt;
    let root = std::env::temp_dir().join(format!("gnomac-fake-vm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("m");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("machine.json"), r#"{"desktop":"gnome","distro":"fedora","version":"45","user":"me","cpus":0,"memory_mib":0}"#).unwrap();
    std::fs::write(dir.join("port"), "1\n").unwrap();
    let lock = File::create(dir.join("lock")).unwrap();
    if state == "running" {
        lock.try_lock().unwrap();
        std::mem::forget(lock); // held as long as the tests run
    }
    let vm = Vm { bin: root.join("ssh.sh"), engine: root.join("start.sh"), root };
    for (file, text) in [(&vm.bin, body), (&vm.engine, "exit 1")] {
        std::fs::write(file, format!("#!/bin/bash\n{text}\n")).unwrap();
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    vm
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As sshd does it: the command is one string for a shell. macOS has no `timeout`.
    const SSHD: &str = r#"timeout() { shift 3; "$@"; }; export -f timeout; exec bash -c "${!#}""#;

    fn gone(vm: &Vm) {
        std::fs::remove_dir_all(&vm.root).unwrap();
    }

    #[test]
    fn output_within_kills_a_hung_child() {
        let t = Instant::now();
        assert!(output_within(Command::new("sleep").arg("5"), Duration::from_millis(200)).is_err());
        assert!(t.elapsed() < Duration::from_secs(2));
        let o = output_within(Command::new("echo").arg("hi"), Duration::from_secs(5)).unwrap();
        assert_eq!(o.stdout, b"hi\n");
    }

    const NASTY: &[&str] = &[
        "",
        "a b",
        "  two  spaces ",
        "o'brien",
        "''",
        r#"say "hi""#,
        "$HOME `id` $(id) ${x}",
        "line one\nline 'two'\n",
        "\t",
        r"back\slash \\ \n \' end\",
        "*",
        "~",
        "-n",
        "--",
        ";exit 3",
        "a&b|c>d<e#f",
        "!!",
        "ä€🐧",
        "print('x\\n', \"$y\")",
    ];

    /// Python: are its arguments the ones it reads?
    const SAME: &str = "import sys\nprint(repr(sys.argv[1:]) == sys.stdin.read(), 'it''s', \"\\\\\")\n";

    fn nasty_list() -> Vec<u8> {
        Command::new("python3").args(["-c", "import sys; sys.stdout.write(repr(sys.argv[1:]))"]).args(NASTY).output().unwrap().stdout
    }

    #[test]
    fn arguments_arrive_as_they_are() {
        let args: Vec<&str> = [&["printf", r"<%s>\0"], NASTY].concat();
        let want: String = NASTY.iter().map(|a| format!("<{a}>\0")).collect();
        for shell in ["/bin/bash", "/bin/zsh", "/bin/sh"] {
            let out = Command::new(shell).args(["-c", &command(&args)]).output().unwrap();
            assert_eq!(String::from_utf8_lossy(&out.stdout), want, "{shell}");
        }
        assert_eq!(quote(r"a'b\c"), r"'a'\''b'\\'c'");
        // the whole way: a Python script, its arguments and its input
        let vm = fake_vm("args", "running", SSHD);
        assert_eq!(vm.python("m", SAME, NASTY, &nasty_list(), QUICK).unwrap(), "True its \\\n");
        gone(&vm);
    }

    #[test]
    fn as_root_and_limits_inside_linux() {
        let vm = fake_vm("root", "running", r#"echo "${!#}""#);
        let said = |root| String::from_utf8(vm.exec("m", root, &["id"], b"", QUICK).unwrap().stdout).unwrap();
        assert_eq!((said(false).as_str(), said(true).as_str()), ("'timeout' '-k' '10' '20' 'id'\n", "'sudo' '-n' 'timeout' '-k' '10' '20' 'id'\n"));
        assert_eq!(vm.ask("m", "x").unwrap(), "'timeout' '-k' '10' '120' 'bash' '-s'\n");
        assert_eq!(vm.script("m", "x", &mut |_| {}).unwrap(), "'bash' '-s'\n");
        gone(&vm);
        // ended by Linux's own timeout
        let vm = fake_vm("late", "running", "exit 124");
        assert!(vm.python("m", "", &[], b"", QUICK).unwrap_err().contains("not done within 20 s"));
        assert!(vm.check("m", "x").unwrap_err().starts_with(NO_ANSWER));
        assert_eq!(vm.script("m", "x", &mut |_| {}).unwrap_err(), "script failed");
        gone(&vm);
    }

    #[test]
    fn a_look_inside_never_starts_a_machine_and_never_hangs() {
        let o = fake_vm("up", "running", SSHD);
        assert_eq!(o.peek("m", "echo a; echo b >&2", QUICK).unwrap(), "a\nb\n");
        assert_eq!(o.peek("m", "echo why; exit 3", QUICK).unwrap_err(), "why");
        assert!(o.peek("other", "true", QUICK).is_err());
        let t = Instant::now();
        assert!(o.script_within("m", "echo a; sleep 9", Some(Duration::from_millis(300)), &mut |_| {}).unwrap_err().contains("no answer"));
        assert!(t.elapsed() < Duration::from_secs(3));
        assert_eq!((o.check("m", "true"), o.check("m", "exit 3")), (Ok(true), Ok(false)));
        assert!(o.script("m", "if", &mut |_| {}).unwrap_err().contains("syntax error"));
        let mark = std::env::temp_dir().join(format!("gnomac-asked-{}", std::process::id()));
        let down = fake_vm("down", "stopped", &format!("touch {}", mark.display()));
        assert!(down.peek("m", "true", QUICK).unwrap_err().contains("not running") && !mark.exists());
        assert!(down.check("m", "true").is_err(), "unknown is not 'no'");
        [o, down].iter().for_each(gone);
    }

    #[test]
    fn what_ssh_says_when_it_fails() {
        let vm = fake_vm("sshfail", "running", "echo 'ControlSocket /x already exists, disabling multiplexing' >&2; echo 'Connection refused' >&2; exit 255");
        assert_eq!(vm.check("m", "true").unwrap_err(), "no answer from machine 'm': Connection refused");
        assert_eq!(vm.python("m", "", &[], b"", QUICK).unwrap_err(), "no answer from machine 'm': Connection refused");
        assert!(ssh_error("@@@\nHost key verification failed.\n").contains("wrong host key"));
        gone(&vm);
    }

    #[test]
    fn machines_in_a_folder() {
        let vm = fake_vm("list", "stopped", "");
        let other = vm.root.join("other");
        for not in ["no-json", "Upper", ".deleted-x"] {
            std::fs::create_dir(vm.root.join(not)).unwrap();
        }
        std::fs::create_dir(&other).unwrap();
        std::fs::write(other.join("machine.json"), r#"{"distro":"archlinux","user":"me"}"#).unwrap();
        std::fs::write(other.join("disk.img"), vec![1; 4096]).unwrap();
        // another program holds its lock, as the engine does
        let hold = r#"use Fcntl ":flock"; open F, ">", $ARGV[0]; flock F, LOCK_EX | LOCK_NB or exit 1; $| = 1; print "held\n"; <STDIN>"#;
        let mut held = Command::new("/usr/bin/perl").args(["-e", hold]).arg(other.join("lock")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        BufReader::new(held.stdout.take().unwrap()).read_line(&mut String::new()).unwrap();
        let all = vm.machines().unwrap();
        assert_eq!(
            all.iter().map(|m| (m.name.as_str(), m.running(), m.system())).collect::<Vec<_>>(),
            [("m", false, "Fedora 45".to_string()), ("other", true, "Arch Linux".into())]
        );
        assert!(all.iter().all(|m| m.made && !m.unfinished && m.called == m.name), "of an older Gnomac: no name of their own, and finished");
        assert_eq!((all[0].disk_bytes, all[0].user.as_str(), all[1].disk_bytes >= 4096), (0, "me", true));
        assert!(vm.snapshot("other", Some("s")).unwrap_err().contains("shut it down first"));
        assert!(vm.delete("other").is_err() && other.exists());
        drop(held.stdin.take());
        held.wait().unwrap();
        assert!(!vm.running("other").unwrap());
        assert_eq!((vm.machine("none"), vm.running("none"), vm.machine("no-json")), (Ok(None), Ok(false), Ok(None)));
        std::fs::write(other.join("machine.json"), "{").unwrap();
        assert!(vm.machine("other").is_err() && vm.machine("m").is_ok(), "unreadable is not 'gone', and no other machine's business");
        let all = vm.machines().unwrap();
        assert!(all[0].problem.is_none() && all[1].problem.as_ref().unwrap().contains("can't be read"));
        // the folder of all machines leads to a disk that isn't connected
        let away = Vm { root: vm.root.join("away/machines"), ..vm.clone() };
        assert_eq!(away.machines(), Ok(vec![]));
        std::os::unix::fs::symlink("/Volumes/not there", vm.root.join("away")).unwrap();
        assert!(away.machines().is_err());
        gone(&vm);
    }

    #[test]
    fn a_machine_is_known_before_it_is_made() {
        let vm = fake_vm("draft", "stopped", "");
        assert!(vm.free("new") && !vm.free("m") && vm.saved("new") == Ok(None) && vm.change("new", |_| {}).is_err());
        vm.ask_for("new", &serde_json::json!({"desktop": "kde", "name": "Work"})).unwrap();
        assert!(
            !vm.free("new") && vm.ask_for("new", &Value::Null).is_err() && vm.ask_for("m", &Value::Null).is_err() && vm.ask_for("../x", &Value::Null).is_err()
        );
        vm.change("new", |v| v["name"] = "Play".into()).unwrap();
        let all = vm.machines().unwrap();
        assert_eq!((all[0].called.as_str(), all[0].desktop, all[0].made, all[0].unfinished, all[0].running()), ("Play", Desktop::Kde, false, true, false));
        assert_eq!((vm.machine("new"), vm.delete("new").is_err()), (Ok(None), true), "nothing to start or delete yet");
        vm.forget("new").unwrap();
        assert!(vm.free("new") && vm.forget("../m").is_err() && vm.machines().unwrap().len() == 1);
        std::fs::create_dir(vm.root.join("something")).unwrap();
        assert!(!vm.free("something"));
        gone(&vm);
    }

    #[test]
    fn two_at_once_need_a_big_enough_mac() {
        let auto = |gb: u64| Resources::default().on((8, gb << 10)).memory_mib;
        let ask = |gb: u64| short_of_memory(2 * auto(gb), gb << 10);
        assert_eq!([8, 16, 24, 32, 36, 64].map(ask), [true, true, true, true, false, false]);
    }

    #[test]
    fn what_deleting_brings() {
        let vm = fake_vm("space", "stopped", "");
        let disk = vm.root.join("m/disk.img");
        std::fs::write(&disk, vec![7; 8 << 20]).unwrap();
        File::open(&disk).unwrap().sync_all().unwrap();
        vm.snapshot("m", Some("a")).unwrap();
        let mib = || (vm.machine("m").unwrap().unwrap().space + (1 << 19)) >> 20;
        assert_eq!(mib(), 8, "a snapshot shares the disk's blocks: they count once");
        std::fs::write(&disk, vec![8; 8 << 20]).unwrap();
        File::open(&disk).unwrap().sync_all().unwrap();
        assert_eq!(mib(), 16, "now each has its own");
        gone(&vm);
    }

    #[test]
    fn asking_whether_it_runs_takes_no_lock() {
        let vm = fake_vm("ask", "stopped", "");
        let file = File::open(vm.root.join("m/lock")).unwrap();
        let end = Instant::now() + Duration::from_millis(300);
        let asks = std::thread::spawn({
            let vm = vm.clone();
            move || {
                while Instant::now() < end {
                    vm.running("m").unwrap();
                }
            }
        });
        while Instant::now() < end {
            file.try_lock().unwrap();
            file.unlock().unwrap();
        }
        asks.join().unwrap();
        gone(&vm);
    }

    #[test]
    fn snapshot_change_restore() {
        let vm = fake_vm("snap", "stopped", "");
        let (dir, disk) = (vm.root.join("m"), vm.root.join("m/disk.qcow2"));
        assert!(vm.snapshot("m", Some("a")).is_err(), "no disk");
        std::fs::write(&disk, "one").unwrap();
        assert_eq!(vm.snapshots("m").unwrap(), []);
        assert_eq!(vm.snapshot("m", Some("a.1")).unwrap(), "a.1");
        assert!(vm.snapshot("m", Some("a.1")).unwrap_err().contains("already"));
        for bad in ["", "../x", ".x", "a/b", "a b"] {
            assert!(vm.snapshot("m", Some(bad)).is_err() && vm.restore("m", bad).is_err() && vm.delete_snapshot("m", bad).is_err(), "{bad}");
        }
        std::fs::write(&disk, "two").unwrap();
        let was = vm.restore("m", "a.1").unwrap();
        assert_eq!(std::fs::read_to_string(&disk).unwrap(), "one");
        assert_eq!(vm.snapshots("m").unwrap().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["a.1", &was]);
        // the disk from before is there still, and comes back; twice in one second as well
        let again = vm.restore("m", &was).unwrap();
        assert_eq!(std::fs::read_to_string(&disk).unwrap(), "two");
        assert!(again != was && vm.snapshots("m").unwrap().len() == 3);
        // changing the disk changes no snapshot
        std::fs::write(&disk, "three").unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("snapshots/a.1.qcow2")).unwrap(), "one");
        // a snapshot in the other format: one disk afterwards, not two
        std::fs::write(dir.join("snapshots/raw.img"), "raw").unwrap();
        vm.restore("m", "raw").unwrap();
        assert!(!disk.exists() && std::fs::read_to_string(super::disk(&dir).unwrap()).unwrap() == "raw");
        vm.delete_snapshot("m", "raw").unwrap();
        assert!(vm.restore("m", "raw").is_err() && dir.join("disk.img").exists());
        assert!(vm.snapshot("m", None).unwrap().starts_with("20"));
        gone(&vm);
    }

    #[test]
    fn delete_stays_inside() {
        let vm = fake_vm("del", "stopped", "");
        let outside = std::env::temp_dir().join(format!("gnomac-outside-{}", std::process::id()));
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("machine.json"), "{}").unwrap();
        std::os::unix::fs::symlink(&outside, vm.root.join("link")).unwrap();
        std::fs::create_dir(vm.root.join("plain")).unwrap();
        let up = format!("../{}", outside.file_name().unwrap().to_str().unwrap());
        for bad in ["", ".", "..", "/", "m/", "m/..", "link", "plain", "none", &up, outside.to_str().unwrap()] {
            assert!(vm.delete(bad).is_err(), "{bad}");
        }
        assert!(outside.join("machine.json").exists() && vm.root.join("plain").exists() && vm.root.join("m").exists());
        // a link inside a machine goes, what it leads to stays
        std::os::unix::fs::symlink(&outside, vm.root.join("m/files")).unwrap();
        vm.delete("m").unwrap();
        assert!(vm.machine("m").unwrap().is_none());
        let all = vm.machines().unwrap();
        assert!(all.len() == 1 && all[0].name == "link" && all[0].problem.is_some() && outside.join("machine.json").exists());
        assert!(!std::fs::read_dir(&vm.root).unwrap().flatten().any(|f| f.file_name().to_string_lossy().starts_with(".deleted")));
        std::fs::remove_dir_all(&outside).unwrap();
        gone(&vm);
    }

    #[test]
    fn resources() {
        let vm = fake_vm("res", "stopped", "");
        let dir = vm.root.join("m");
        let r = |disk_bytes| Resources { cpu: 4, memory_mib: 8192, disk_bytes };
        vm.set_resources("m", r(0)).unwrap();
        assert_eq!(vm.resources("m").unwrap(), r(0));
        assert_eq!(settings(&dir).unwrap()["user"], "me", "the rest stays");
        // qcow2: read from the header, not changed
        let mut head = vec![0; 32];
        head[24..].copy_from_slice(&(20u64 << 30).to_be_bytes());
        std::fs::write(dir.join("disk.qcow2"), &head).unwrap();
        assert_eq!(vm.resources("m").unwrap().disk_bytes, 20 << 30);
        assert!(vm.set_resources("m", r(40 << 30)).is_err() && std::fs::read(dir.join("disk.qcow2")).unwrap() == head);
        vm.set_resources("m", r(20 << 30)).unwrap();
        // raw: grows, never shrinks
        std::fs::rename(dir.join("disk.qcow2"), dir.join("disk.img")).unwrap();
        vm.set_resources("m", r(1 << 30)).unwrap();
        assert!(vm.set_resources("m", r(1 << 20)).unwrap_err().contains("smaller"));
        assert_eq!(vm.resources("m").unwrap(), r(1 << 30));
        assert!(vm.machine("m").unwrap().unwrap().disk_bytes < 1 << 20, "a larger disk takes no space");
        gone(&vm);
    }

    #[test]
    fn start_restart_stop() {
        let vm = fake_vm("life", "stopped", "[ -e again ] || exit 255");
        let dir = vm.root.join("m");
        let engine = |body: &str| std::fs::write(&vm.engine, format!("#!/bin/bash\n{body}\n")).unwrap();
        for (code, says) in [(0, "shut down"), (12, "missing"), (3, "win.log")] {
            engine(&format!("exit {code}"));
            assert!(vm.start("m").unwrap_err().contains(says), "{code}");
        }
        // as the real one locks: the first Linux asks for a restart, the second stays until its window is closed
        engine(
            r#"cd "$1"; echo "$CPUS $RAM" >>given; [ -e again ] || { touch again; exit 10; }; [ -p ctl ] || mkfifo ctl
               exec 7<>ctl 8>>lock; lockf -s -t 0 8 || exit 11; read -r c <&7; [ "$c" = close ] || exit 9"#,
        );
        vm.set_resources("m", Resources { cpu: 4, ..Default::default() }).unwrap();
        vm.start("m").unwrap();
        assert!(vm.running("m").unwrap());
        let given = format!("4 {}\n", Resources::default().on(mac()).memory_mib);
        assert_eq!(std::fs::read_to_string(dir.join("given")).unwrap(), given.repeat(2), "at the restart too");
        vm.start("m").unwrap(); // already there
        vm.stop("m").unwrap();
        assert!(!vm.running("m").unwrap());
        vm.stop("m").unwrap(); // nothing to do
        gone(&vm);
    }

    #[test]
    fn nothing_outlives_the_window() {
        let vm = fake_vm("left", "stopped", "");
        let dir = vm.root.join("m");
        let engine = |body: &str| std::fs::write(&vm.engine, format!("#!/bin/bash\ncd \"$1\"; echo >>runs; {body}\n")).unwrap();
        // one holds this machine's lock, one another file
        engine("exec 8>>lock; lockf -s -t 0 8 || exit 11; sleep 60 & echo $! >left; exec 8>>other; sleep 60 & echo $! >not; exit 3");
        assert_eq!(vm.watch("m", false), Ok(Some(3)));
        let alive = |f: &str| unsafe { libc::kill(std::fs::read_to_string(dir.join(f)).unwrap().trim().parse().unwrap(), 0) } == 0;
        std::thread::sleep(Duration::from_millis(200));
        assert!(!alive("left") && alive("not") && !vm.running("m").unwrap());
        // another start's: left alone
        engine("exec 8>>lock; lockf -s -t 0 8 || exit 11; sleep 60 & echo $! >next; sleep 0.2; echo 1 >pid; exit 3");
        assert_eq!(vm.watch("m", false), Ok(Some(3)));
        assert!(alive("next"));
        engine("exit 11"); // the lock is held by that one
        assert_eq!(vm.watch("m", false), Ok(Some(11)));
        assert!(alive("next") && vm.running("m").unwrap());
        for f in ["not", "next"] {
            unsafe { libc::kill(std::fs::read_to_string(dir.join(f)).unwrap().trim().parse().unwrap(), libc::SIGKILL) };
        }
        // asks for a restart again and again
        std::fs::remove_file(dir.join("runs")).unwrap();
        engine("exit 10");
        assert_eq!(vm.watch("m", false), Ok(Some(10)));
        assert_eq!(std::fs::read_to_string(dir.join("runs")).unwrap().len(), 5);
        gone(&vm);
    }

    /// The real ssh against a real sshd, run by this user on 127.0.0.1.
    #[test]
    fn the_right_host_key_only() {
        let vm = fake_vm("sshd", "running", "");
        let vm = Vm { bin: "/usr/bin/ssh".into(), ..vm };
        let dir = vm.root.join("m");
        let at = |f: &str| dir.join(f).display().to_string();
        for key in ["key", "host", "wrong"] {
            run_cmd(Command::new("/usr/bin/ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-f", &at(key)]), "ssh-keygen").unwrap();
        }
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let user = run_cmd(Command::new("/usr/bin/id").arg("-un"), "id").unwrap();
        std::fs::write(dir.join("port"), port.to_string()).unwrap();
        std::fs::write(dir.join("machine.json"), format!(r#"{{"user":"{}"}}"#, user.trim())).unwrap();
        // macOS has no `timeout`: a stand-in on the way to the command
        let first = r#"timeout() { shift 3; "$@"; }; export -f timeout; exec bash -c "$SSH_ORIGINAL_COMMAND""#;
        std::fs::write(dir.join("first.sh"), first).unwrap();
        let conf = format!(
            "ListenAddress 127.0.0.1:{port}\nHostKey \"{}\"\nAuthorizedKeysFile \"{}\"\nStrictModes no\nUsePAM no\nPidFile none\nForceCommand bash {}\n",
            at("host"),
            at("key.pub"),
            quote(&at("first.sh"))
        );
        std::fs::write(dir.join("sshd.conf"), conf).unwrap();
        let mut sshd =
            Command::new("/usr/sbin/sshd").args(["-D", "-e", "-f", &at("sshd.conf")]).stderr(File::create(dir.join("sshd.log")).unwrap()).spawn().unwrap();
        let known = |key: &str| {
            let key = std::fs::read_to_string(dir.join(key)).unwrap();
            std::fs::write(dir.join("known_hosts"), format!("[127.0.0.1]:* {key}")).unwrap();
        };
        let result = std::panic::catch_unwind(|| {
            known("wrong.pub");
            let mut e = String::new();
            for _ in 0..50 {
                e = vm.exec("m", false, &["true"], b"secret", QUICK).unwrap_err();
                if !e.contains("refused") {
                    break; // sshd listens
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let log = std::fs::read_to_string(dir.join("sshd.log")).unwrap();
            assert!(e.contains("wrong host key"), "ssh: {e}\nsshd: {log}");
            assert!(vm.check("m", "true").is_err(), "not 'no'");
            std::fs::write(dir.join("known_hosts"), "").unwrap();
            assert!(vm.check("m", "true").unwrap_err().contains("wrong host key"), "an unknown key is no better");
            assert!(!std::fs::read_to_string(dir.join("sshd.log")).unwrap().contains("Accepted"));
            known("host.pub");
            let t = Instant::now();
            assert_eq!(vm.python("m", SAME, NASTY, &nasty_list(), QUICK).unwrap(), "True its \\\n");
            assert_eq!(vm.peek("m", "echo a; echo b >&2", QUICK).unwrap(), "a\nb\n");
            assert_eq!(vm.check("m", "exit 3"), Ok(false));
            // several at once, and all of it over one login
            std::thread::scope(|s| {
                (0..6).for_each(|i| {
                    drop(s.spawn({
                        let vm = &vm;
                        move || assert_eq!(vm.ask("m", &format!("sleep 0.2; echo {i}")).unwrap(), format!("{i}\n"))
                    }))
                })
            });
            assert_eq!(std::fs::read_to_string(dir.join("sshd.log")).unwrap().matches("Accepted publickey").count(), 1);
            assert!(t.elapsed() < Duration::from_secs(20), "the shared connection holds nobody up");
            assert!(vm.script_within("m", "sleep 9", Some(Duration::from_millis(300)), &mut |_| {}).unwrap_err().contains("no answer"));
        });
        let _ = vm.ssh("m").unwrap().args(["-O", "exit"]).output();
        let _ = sshd.kill();
        let _ = sshd.wait();
        if let Err(e) = result {
            eprintln!("{}", std::fs::read_to_string(dir.join("sshd.log")).unwrap_or_default());
            std::panic::resume_unwind(e);
        }
        gone(&vm);
    }

    /// The real engine and a real Linux, for a person to run: GNOMAC_DATA, GNOMAC_ENGINE and GNOMAC_MACHINE set, that machine
    /// off, and then: cargo test real_linux -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_linux() {
        assert!(std::env::var_os("GNOMAC_DATA").is_some());
        let (vm, m) = (require().unwrap(), std::env::var("GNOMAC_MACHINE").unwrap());
        let t = Instant::now();
        let say = |what: &str| println!("[{:5.1} s] {what}", t.elapsed().as_secs_f64());
        let boot = || vm.ask(&m, "cat /proc/sys/kernel/random/boot_id").unwrap();
        vm.start(&m).unwrap();
        say("started");
        assert_eq!(vm.exec(&m, true, &["id", "-u"], b"", QUICK).unwrap().stdout, b"0\n");
        assert_eq!(vm.python(&m, SAME, NASTY, &nasty_list(), QUICK).unwrap(), "True its \\\n");
        // out of time: ended in Linux too, whichever of the two limits comes first
        assert!(vm.peek(&m, "sleep 98765", Duration::from_secs(1)).is_err());
        assert!(vm.exec(&m, true, &["sleep", "98764"], b"", Duration::from_secs(1)).unwrap_err().contains("not done within"));
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(vm.peek(&m, "pgrep -fx 'sleep 9876[45]' || echo none", QUICK).unwrap(), "none\n");
        say("limits end the program in Linux");
        assert!(vm.snapshot(&m, None).unwrap_err().contains("shut it down"));
        vm.ask(&m, "echo one > ~/gnomac-test; sync").unwrap();
        vm.stop(&m).unwrap();
        say("stopped");
        let name = vm.snapshot(&m, None).unwrap();
        say("snapshot");
        vm.start(&m).unwrap();
        vm.ask(&m, "echo two > ~/gnomac-test; sync").unwrap();
        let before = boot();
        let _ = vm.exec(&m, true, &["systemctl", "reboot"], b"", QUICK);
        std::thread::sleep(Duration::from_secs(3)); // as if someone waited for it to be back
        while vm.check(&m, "true").is_err() {
            assert!(t.elapsed() < SLOW * 2);
            std::thread::sleep(Duration::from_millis(300));
        }
        assert_ne!(before, boot());
        say("Linux restarted itself");
        assert_eq!(vm.ask(&m, "cat ~/gnomac-test").unwrap(), "two\n");
        vm.stop(&m).unwrap();
        let kept = vm.restore(&m, &name).unwrap();
        vm.start(&m).unwrap();
        assert_eq!(vm.ask(&m, "cat ~/gnomac-test").unwrap(), "one\n");
        say("restored");
        vm.stop(&m).unwrap();
        [name, kept].iter().for_each(|n| vm.delete_snapshot(&m, n).unwrap());
    }

    #[test]
    fn texts() {
        assert_eq!(error_text("a\n\n b \n"), "a b");
        assert_eq!(error_text(""), "failed");
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(6787661824), "6.3 GiB");
        assert_eq!(utc(SystemTime::UNIX_EPOCH + Duration::from_secs(1_766_223_343)), "2025-12-20 09:35 UTC");
        assert_eq!(python_error("said\n"), "said");
    }
}
