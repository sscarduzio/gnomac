//! OrbStack: detection, and the `orbctl` commands the app drives. Parsing is kept in pure functions (tested below).
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

/// 2.3.0 added GPU (Venus) and GUI (Wayland) support for machines.
pub const MIN_VERSION: (u32, u32, u32) = (2, 3, 0);
pub const DOWNLOAD_URL: &str = "https://orbstack.dev/download";

#[derive(Debug, Clone, PartialEq)]
pub enum Detect {
    NotInstalled,
    TooOld(String),
    /// App present but its CLI is missing (should not happen with an intact bundle)
    NoCli,
    Ready {
        orbctl: PathBuf,
        version: String,
    },
}

pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let mut it = s.trim().split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse().ok());
    Some((it.next()??, it.next().flatten().unwrap_or(0), it.next().flatten().unwrap_or(0)))
}

pub fn version_ok(s: &str) -> bool {
    parse_version(s).is_some_and(|v| v >= MIN_VERSION)
}

pub fn detect() -> Detect {
    let apps = [PathBuf::from("/Applications/OrbStack.app"), PathBuf::from(crate::app::mac_home()).join("Applications/OrbStack.app")];
    let Some(app) = apps.iter().find(|p| p.is_dir()) else { return Detect::NotInstalled };
    let version = Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    if !version_ok(&version) {
        return Detect::TooOld(version);
    }
    // A Finder-launched app has no Homebrew PATH: use the CLI inside the bundle first.
    let clis = [app.join("Contents/MacOS/bin/orbctl"), PathBuf::from("/opt/homebrew/bin/orbctl"), PathBuf::from("/usr/local/bin/orbctl")];
    match clis.into_iter().find(|p| p.exists()) {
        Some(orbctl) => Detect::Ready { orbctl, version },
        None => Detect::NoCli,
    }
}

pub fn detect_orb() -> Option<Orb> {
    match detect() {
        Detect::Ready { orbctl, .. } => Some(Orb { bin: orbctl }),
        _ => None,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Machine {
    pub name: String,
    pub state: String,
    pub distro: String,
    pub version: String,
    pub disk_bytes: u64,
    pub user: String,
    pub ip4: String,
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

pub fn parse_machines(json: &str) -> Result<Vec<Machine>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("orbctl list: {e}"))?;
    let arr = v.as_array().ok_or("orbctl list: not an array")?;
    Ok(arr.iter().map(machine_from).collect())
}

fn machine_from(m: &Value) -> Machine {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    Machine {
        name: s(&m["name"]),
        state: s(&m["state"]),
        distro: s(&m["image"]["distro"]),
        version: s(&m["image"]["version"]),
        disk_bytes: m["disk_size"].as_u64().unwrap_or(0),
        user: s(&m["config"]["default_username"]),
        ip4: s(&m["ip4"]),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub name: String,
    pub created: String,
}

pub fn parse_snapshots(json: &str) -> Result<Vec<Snapshot>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("orbctl snapshot list: {e}"))?;
    let arr = v.as_array().ok_or("orbctl snapshot list: not an array")?;
    Ok(arr
        .iter()
        .map(|s| {
            let r = if s["record"].is_object() { &s["record"] } else { s };
            let created = r["created_at"].as_str().unwrap_or_default();
            // "2026-12-20T09:35:43.96Z" -> "2026-12-20 09:35 UTC"
            let created = match (created.get(..10), created.get(11..16)) {
                (Some(d), Some(t)) => format!("{d} {t} UTC"),
                _ => created.to_string(),
            };
            Snapshot { name: r["name"].as_str().unwrap_or_default().to_string(), created }
        })
        .collect())
}

/// Windows from `orbctl apps list --format json` whose title matches `rule` (see Desktop::window_rule). After
/// `orb rename` the title keeps the machine's old name until the desktop restarts: a lone Gnomac window named after a
/// machine that no longer exists is still ours. `machines` (asked only then) lists the existing ones.
pub fn parse_window_ids(json: &str, rule: &str, machines: impl FnOnce() -> Result<Vec<String>, String>) -> Result<Vec<u64>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("orbctl apps list: {e}"))?;
    let wins = v["windows"].as_array().map(Vec::as_slice).unwrap_or_default();
    let named = |f: &dyn Fn(&str) -> bool| -> Vec<(u64, &str)> {
        wins.iter().filter_map(|w| Some((w["id"].as_u64()?, w["title"].as_str()?))).filter(|(_, t)| f(t)).collect()
    };
    let ours = named(&|t| if rule == crate::provision::KWIN_OUTPUT { t.contains(rule) } else { t == rule });
    let Some((prefix, _)) = rule.split_once(" — ").filter(|_| ours.is_empty()) else {
        return Ok(ours.into_iter().map(|w| w.0).collect());
    };
    let prefix = format!("{prefix} — ");
    Ok(match named(&|t| t.starts_with(&prefix)).as_slice() {
        [(id, t)] if !machines()?.iter().any(|m| m == &t[prefix.len()..]) => vec![*id],
        _ => vec![],
    })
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

/// Per-machine limits from `orbctl config show` (0 = no limit / automatic).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Resources {
    pub cpu: u64,
    pub memory_mib: u64,
    pub disk_bytes: u64,
}

pub fn parse_resources(config_show: &str, machine: &str) -> Resources {
    let mut r = Resources::default();
    let prefix = format!("machine.{machine}.");
    for (k, v) in config_show.lines().filter_map(|l| l.split_once(": ")) {
        let n = v.trim().parse().unwrap_or(0);
        match k.strip_prefix(&prefix) {
            Some("cpu") => r.cpu = n,
            Some("memory_mib") => r.memory_mib = n,
            Some("disk_bytes") => r.disk_bytes = n,
            _ => {}
        }
    }
    r
}

/// orbctl prints "<error>" then "Run 'orbctl --help' for usage.": keep the error.
pub fn error_text(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("Run 'orbctl")).collect();
    if lines.is_empty() { "failed".into() } else { lines.join(" ") }
}

/// What a failed script said. Of a Python traceback only its last line, which says what went wrong; the rest is logged.
fn python_error(said: &str) -> String {
    if said.contains("Traceback (most recent call last)") {
        crate::app::log(said);
        return said.trim().lines().last().unwrap_or_default().to_string();
    }
    said.trim().to_string()
}

/// Thin wrapper around one `orbctl` binary (orbctl and orb are the same program).
#[derive(Clone)]
pub struct Orb {
    pub bin: PathBuf,
}

/// Limits for `Orb::peek`: a look inside, and a small action (closing the desktop, applying preferences).
pub const QUICK: Duration = Duration::from_secs(20);
pub const SLOW: Duration = Duration::from_secs(120);
const NO_ANSWER: &str = "no answer from machine";

/// Read-only queries: answered in well under a second normally.
fn query_deadline(args: &[&str]) -> Option<Duration> {
    let quick =
        matches!(args, ["list", ..] | ["snapshot", "list", ..] | ["config", "show", ..] | ["apps", "list", ..] | ["create", "--list"] | ["version", ..]);
    quick.then_some(QUICK)
}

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
    let end = std::time::Instant::now() + limit;
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if std::time::Instant::now() > end {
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

/// The OrbStack CLI, or why Gnomac can't use it.
pub fn require() -> Result<Orb, String> {
    detect_orb().ok_or_else(|| format!("OrbStack {} or newer is needed: {DOWNLOAD_URL}", min_version()))
}

pub fn min_version() -> String {
    format!("{}.{}.{}", MIN_VERSION.0, MIN_VERSION.1, MIN_VERSION.2)
}

impl Orb {
    /// Run a Python script in the machine with `input` on its stdin (secrets stay off the command line).
    /// Returns its stdout; an error carries its output.
    /// `args` become sys.argv[1..].
    pub fn python(&self, machine: &str, code: &str, args: &[&str], input: &[u8], limit: Duration) -> Result<String, String> {
        let secs = limit.as_secs().to_string();
        let mut cmd = Command::new(&self.bin);
        // stopped inside the machine (a killed orbctl may leave it running there); the Mac's own limit is for an orbctl that hangs
        cmd.args(["run", "-m", machine, "timeout", "-k", "10", &secs, "python3", "-c", code]).args(args);
        let late = || format!("it was not done within {secs} s and was stopped: try again");
        let out = output_fed(&mut cmd, input.to_vec(), limit + Duration::from_secs(20)).map_err(|_| late())?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
        }
        if matches!(out.status.code(), Some(124 | 137)) {
            return Err(late());
        }
        let all = [out.stdout, out.stderr].concat();
        Err(python_error(&String::from_utf8_lossy(&all)))
    }

    /// orbctl with no stdin. Queries the poller makes every few seconds get a deadline (a wedged OrbStack must not
    /// pile up processes); long operations (start, export, snapshot restore, ...) have none.
    pub fn run(&self, args: &[&str]) -> Result<String, String> {
        let what = format!("orbctl {}", args.first().unwrap_or(&""));
        let out = match query_deadline(args) {
            Some(d) => output_within(Command::new(&self.bin).args(args), d).map_err(|e| format!("{what}: {e}"))?,
            None => Command::new(&self.bin).args(args).stdin(Stdio::null()).output().map_err(|e| format!("orbctl: {e}"))?,
        };
        ok(out, &what)
    }

    pub fn machines(&self) -> Result<Vec<Machine>, String> {
        parse_machines(&self.run(&["list", "--format", "json"])?)
    }

    pub fn machine(&self, name: &str) -> Result<Option<Machine>, String> {
        Ok(self.machines()?.into_iter().find(|m| m.name == name))
    }

    pub fn snapshots(&self, name: &str) -> Result<Vec<Snapshot>, String> {
        parse_snapshots(&self.run(&["snapshot", "list", name, "--format", "json"])?)
    }

    pub fn resources(&self, machine: &str) -> Result<Resources, String> {
        Ok(parse_resources(&self.run(&["config", "show"])?, machine))
    }

    /// Takes effect at the machine's next start.
    pub fn set_resources(&self, machine: &str, r: Resources) -> Result<(), String> {
        for (k, v) in [("cpu", r.cpu), ("memory_mib", r.memory_mib), ("disk_bytes", r.disk_bytes)] {
            self.run(&["config", "set", &format!("machine.{machine}.{k}"), &v.to_string()])?;
        }
        Ok(())
    }

    pub fn window_ids(&self, rule: &str) -> Result<Vec<u64>, String> {
        parse_window_ids(&self.run(&["apps", "list", "--format", "json"])?, rule, || Ok(self.machines()?.into_iter().map(|m| m.name).collect()))
    }

    /// Is the machine running right now? (Asked fresh: a stopped machine would be booted by `orbctl run`.)
    pub fn running(&self, machine: &str) -> Result<bool, String> {
        Ok(self.machine(machine)?.is_some_and(|m| m.running()))
    }

    /// Run a script in the machine only if it is running now (`script` would boot it), and for `limit` at most.
    pub fn peek(&self, machine: &str, script: &str, limit: Duration) -> Result<String, String> {
        if !self.running(machine)? {
            return Err(format!("machine '{machine}' is not running"));
        }
        self.script_within(machine, script, Some(limit), &mut |_| {})
    }

    /// Run a bash script inside the machine as its default user (boots a stopped one). Lines of stdout and stderr stream
    /// to `log`; stdout is also returned (the guest's stderr is merged into it). The script is wrapped in `{ }` so bash
    /// parses all of it before running anything, and its commands get /dev/null as stdin (otherwise a child reading
    /// stdin would eat the rest of the script).
    pub fn script(&self, machine: &str, script: &str, log: &mut dyn FnMut(&str)) -> Result<String, String> {
        self.script_within(machine, script, None, log)
    }

    pub fn script_within(&self, machine: &str, script: &str, limit: Option<Duration>, log: &mut dyn FnMut(&str)) -> Result<String, String> {
        let mut child = Command::new(&self.bin)
            .args(["run", "-m", machine, "bash", "-s"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("orb: {e}"))?;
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
        let end = limit.map(|l| std::time::Instant::now() + l);
        let mut out = String::new();
        loop {
            let line = match end {
                None => lines.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(t) => lines.recv_timeout(t.saturating_duration_since(std::time::Instant::now())),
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
                    return Err(format!("{NO_ANSWER} '{machine}' within {} s", limit.unwrap_or_default().as_secs()));
                }
            }
        }
        let errs = errs.join().unwrap_or_default();
        errs.lines().for_each(log);
        let status = child.wait().map_err(|e| e.to_string())?;
        if status.success() {
            return Ok(out);
        }
        if !errs.trim().is_empty() {
            return Err(error_text(&errs)); // orbctl itself failed
        }
        Err(out.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("script failed").to_string())
    }

    /// A script that is quick by nature: a machine that doesn't answer is an error, not a wait without end.
    pub fn ask(&self, machine: &str, script: &str) -> Result<String, String> {
        self.script_within(machine, script, Some(SLOW), &mut |_| {})
    }

    /// Does the script exit 0? An error when the machine doesn't answer.
    pub fn check(&self, machine: &str, script: &str) -> Result<bool, String> {
        match self.ask(machine, script) {
            Err(e) if e.starts_with(NO_ANSWER) => Err(e),
            r => Ok(r.is_ok()),
        }
    }
}

pub fn mac_dir_of(machine: &str) -> PathBuf {
    PathBuf::from(crate::app::mac_home()).join("OrbStack").join(machine)
}

/// An orbctl with one machine "m"; `body` is what `orbctl run` does.
#[cfg(test)]
pub fn fake_orb(name: &str, state: &str, body: &str) -> Orb {
    use std::os::unix::fs::PermissionsExt;
    let bin = std::env::temp_dir().join(format!("gnomac-fake-orb-{name}-{}", std::process::id()));
    std::fs::write(&bin, format!("#!/bin/bash\ncase $1 in list) echo '[{{\"name\":\"m\",\"state\":\"{state}\"}}]';; run) {body};; esac\n")).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    Orb { bin }
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::time::{Duration, Instant};

    #[test]
    fn output_within_kills_a_hung_child() {
        let t = Instant::now();
        assert!(super::output_within(Command::new("sleep").arg("5"), Duration::from_millis(200)).is_err());
        assert!(t.elapsed() < Duration::from_secs(2));
        let o = super::output_within(Command::new("echo").arg("hi"), Duration::from_secs(5)).unwrap();
        assert_eq!(o.stdout, b"hi\n");
        assert!(super::query_deadline(&["list", "--format", "json"]).is_some() && super::query_deadline(&["export", "m", "f"]).is_none());
    }

    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_version("2.3.0"), Some((2, 3, 0)));
        assert_eq!(parse_version("2.10"), Some((2, 10, 0)));
        assert_eq!(parse_version("Version: 2.3.1 (2030100)"), Some((2, 3, 1)));
        assert_eq!(parse_version(""), None);
        assert!(version_ok("2.3.0") && version_ok("2.10.0") && version_ok("3.0"));
        assert!(!version_ok("2.2.4") && !version_ok("1.9.9") && !version_ok("garbage"));
    }

    #[test]
    fn machines_from_real_output() {
        // orbctl 2.3.0 `list --format json`, trimmed
        let j = r#"[{"id":"01MA","name":"desk","image":{"distro":"fedora","version":"44","arch":"arm64","variant":"default"},
            "config":{"isolated":false,"default_username":"me"},"state":"running","disk_size":6787661824,"ip4":"192.168.139.219"},
            {"name":"other","image":{"distro":"ubuntu","version":"26.04"},"config":{},"state":"stopped"}]"#;
        let m = parse_machines(j).unwrap();
        assert_eq!(m.len(), 2);
        assert_eq!(
            m[0],
            Machine {
                name: "desk".into(),
                state: "running".into(),
                distro: "fedora".into(),
                version: "44".into(),
                disk_bytes: 6787661824,
                user: "me".into(),
                ip4: "192.168.139.219".into()
            }
        );
        assert_eq!((m[1].state.as_str(), m[1].disk_bytes, m[1].user.as_str()), ("stopped", 0, ""));
        assert_eq!(parse_machines("[]").unwrap(), vec![]);
        assert!(parse_machines("nope").is_err());
        assert!(parse_machines("{}").is_err());
    }

    #[test]
    fn snapshots_from_real_output() {
        let j = r#"[{"record":{"id":"01MA9","machine_name":"og-probe","name":"s1","created_at":"2026-12-20T09:35:43.967086358Z","source_running":true}}]"#;
        assert_eq!(parse_snapshots(j).unwrap(), vec![Snapshot { name: "s1".into(), created: "2026-12-20 09:35 UTC".into() }]);
        assert_eq!(parse_snapshots("[]").unwrap(), vec![]);
        // tolerate a future flat shape
        assert_eq!(parse_snapshots(r#"[{"name":"x","created_at":"?"}]"#).unwrap()[0].name, "x");
    }

    #[test]
    fn windows_by_title() {
        let j = r#"{"running":true,"windows":[
            {"id":712983042552721,"app_id":"org.gnome.Mutter.Mdk","title":"Mutter Development Kit","focused":false},
            {"id":5,"app_id":"org.gnome.Mutter.Mdk","title":"GNOME — gnome","focused":true}]}"#;
        let ids = |j: &str, rule: &str, machines: &[&str]| parse_window_ids(j, rule, || Ok(machines.iter().map(|m| m.to_string()).collect())).unwrap();
        assert_eq!(parse_window_ids(j, "GNOME — gnome", || panic!("exact match: no need to ask")).unwrap(), vec![5]);
        assert_eq!(ids(j, "GNOME — renamed", &["renamed"]), vec![5], "lone window after a rename");
        assert!(ids(j, "GNOME — other", &["gnome", "other"]).is_empty(), "the lone window is another machine's");
        let two = r#"{"windows":[{"id":1,"title":"GNOME — a"},{"id":2,"title":"GNOME — b"}]}"#;
        assert!(ids(two, "GNOME — c", &["c"]).is_empty(), "ambiguous");
        assert_eq!(ids(j, "Mutter Development Kit", &[]), vec![712983042552721]);
        assert_eq!(ids(r#"{"running":false}"#, "x", &[]), Vec::<u64>::new());
        assert!(parse_window_ids(j, "GNOME — x", || Err("no answer".into())).is_err(), "unknown is not 'closed'");
    }

    /// A stand-in orbctl: `list` answers `state`, `run` runs `body`.
    #[test]
    fn a_look_inside_never_boots_a_machine_and_never_hangs() {
        let o = fake_orb("up", "running", "exec bash -s");
        assert_eq!(o.peek("m", "echo a; echo b >&2", QUICK).unwrap(), "a\nb\n");
        assert!(o.peek("m", "exit 3", QUICK).is_err());
        assert!(o.peek("other", "true", QUICK).is_err());
        let t = Instant::now();
        assert!(o.script_within("m", "echo a; sleep 9", Some(Duration::from_millis(300)), &mut |_| {}).unwrap_err().contains("no answer"));
        assert!(t.elapsed() < Duration::from_secs(3));
        assert_eq!((o.check("m", "true"), o.check("m", "exit 3")), (Ok(true), Ok(false)));
        let mark = std::env::temp_dir().join(format!("gnomac-booted-{}", std::process::id()));
        let down = fake_orb("down", "stopped", &format!("touch {}", mark.display()));
        assert!(down.peek("m", "true", QUICK).unwrap_err().contains("not running") && !mark.exists());
        [o.bin, down.bin].iter().for_each(|b| drop(std::fs::remove_file(b)));
    }

    #[test]
    fn resources() {
        let t = "cpu: 9\nmachine.og.cpu: 4\nmachine.og.memory_mib: 8192\nmachine.og.disk_bytes: 0\nmachine.og-2.cpu: 2\nmachine.og.mounts: \n";
        assert_eq!(parse_resources(t, "og"), Resources { cpu: 4, memory_mib: 8192, disk_bytes: 0 });
        assert_eq!(parse_resources(t, "og-2").cpu, 2);
        assert_eq!(parse_resources("", "x"), Resources::default());
    }

    #[test]
    fn errors() {
        assert_eq!(error_text("create 'x': machine already exists: 'x'\nRun 'orbctl --help' for usage.\n"), "create 'x': machine already exists: 'x'");
        assert_eq!(error_text(""), "failed");
    }

    #[test]
    fn bytes() {
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(6787661824), "6.3 GiB");
    }
}
