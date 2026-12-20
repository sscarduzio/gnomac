//! What the GUI and the CLI both do: settings, status, and the machine/window operations.
use crate::bridge::{self, Kind};
use crate::orb::{self, Detect, Machine, Orb, Snapshot};
use crate::provision;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

pub const DEFAULT_MACHINE: &str = "gnome";

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub machine: String,
    pub extras: Vec<String>,
}

impl Config {
    pub fn parse(text: &str) -> Config {
        let mut c = Config { machine: DEFAULT_MACHINE.into(), extras: vec![] };
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            match k.trim() {
                "machine" if valid_machine_name(v.trim()) => c.machine = v.trim().into(),
                "extras" => c.extras = v.split(',').map(str::trim).filter(|e| provision::EXTRAS.iter().any(|(id, _)| id == e)).map(String::from).collect(),
                _ => {}
            }
        }
        c
    }
    pub fn to_text(&self) -> String {
        format!("machine={}\nextras={}\n", self.machine, self.extras.join(","))
    }
    fn path() -> PathBuf {
        bridge::support_dir().join("settings")
    }
    /// ORBGNOME_MACHINE overrides the saved machine name (tests, several desktops).
    pub fn load() -> Config {
        let mut c = Config::parse(&std::fs::read_to_string(Self::path()).unwrap_or_default());
        if let Some(m) = std::env::var("ORBGNOME_MACHINE").ok().filter(|m| valid_machine_name(m)) {
            c.machine = m;
        }
        c
    }
    pub fn save(&self) -> Result<(), String> {
        std::fs::create_dir_all(bridge::support_dir()).map_err(|e| e.to_string())?;
        std::fs::write(Self::path(), self.to_text()).map_err(|e| e.to_string())
    }
}

/// Machine names become hostnames (<name>.orb.local) and appear in shell commands.
pub fn valid_machine_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 63 && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') && !n.starts_with('-')
}

pub fn window_title(machine: &str) -> String {
    format!("GNOME — {machine}") // set by guest/gnome-session.sh via the patched viewer
}

pub fn mac_home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

pub fn log_path() -> PathBuf {
    PathBuf::from(mac_home()).join("Library/Logs/orbgnome.log")
}

#[derive(Debug, Clone, Default)]
pub struct Status {
    pub orb: Option<Detect>,
    pub machine: Option<Machine>,
    /// (steps recorded as current, steps selected); None when the machine is not running
    pub setup: Option<(usize, usize)>,
    pub window: bool,
    pub snapshots: Vec<Snapshot>,
    pub camera: bool,
    pub mic: bool,
    pub error: Option<String>,
}

impl Status {
    pub fn orb(&self) -> Option<Orb> {
        match &self.orb {
            Some(Detect::Ready { orbctl, .. }) => Some(Orb { bin: orbctl.clone() }),
            _ => None,
        }
    }
    pub fn running(&self) -> bool {
        self.machine.as_ref().is_some_and(|m| m.state == "running")
    }
    pub fn set_up(&self) -> bool {
        self.setup.is_some_and(|(d, t)| d == t)
    }
}

/// Gather everything shown in the window. Never starts a stopped machine (`orb -m` would).
pub fn status(cfg: &Config) -> Status {
    let mut s = Status { orb: Some(orb::detect()), camera: bridge::running(Kind::Camera), mic: bridge::running(Kind::Mic), ..Default::default() };
    let Some(o) = s.orb() else { return s };
    match o.machine(&cfg.machine) {
        Ok(m) => s.machine = m,
        Err(e) => {
            s.error = Some(e);
            return s;
        }
    }
    if s.machine.is_none() {
        return s;
    }
    s.snapshots = o.snapshots(&cfg.machine).unwrap_or_default();
    if s.running() {
        s.setup = provision::recorded_done(&o, &cfg.machine, &cfg.extras).ok();
        s.window = find_window(&o, &cfg.machine).is_some();
    }
    s
}

/// Only our titled window counts: the stock viewer's "Mutter Development Kit" could be another machine's.
pub fn find_window(o: &Orb, machine: &str) -> Option<u64> {
    o.window_ids(&window_title(machine)).ok()?.into_iter().next()
}

pub fn require(o: Option<Orb>) -> Result<Orb, String> {
    o.ok_or_else(|| format!("OrbStack {}.{}.{} or newer is needed: {}", orb::MIN_VERSION.0, orb::MIN_VERSION.1, orb::MIN_VERSION.2, orb::DOWNLOAD_URL))
}

/// Create the machine if needed, then provision it. `on` gets progress events.
pub fn setup(o: &Orb, cfg: &Config, on: &mut dyn FnMut(provision::Event)) -> Result<(), String> {
    // A machine still being created (by another click, or an interrupted run) finishes on OrbStack's side.
    let deadline = Instant::now() + Duration::from_secs(600);
    while o.machine(&cfg.machine)?.is_some_and(|m| m.state == "creating") && Instant::now() < deadline {
        std::thread::sleep(Duration::from_secs(2));
    }
    match o.machine(&cfg.machine)? {
        None => {
            on(provision::Event::Line(&format!("creating Fedora 44 machine '{}'", cfg.machine)));
            o.create(&cfg.machine)?;
        }
        Some(m) if m.distro != "fedora" => return Err(format!("machine '{}' exists but is {} {}, not Fedora", m.name, m.distro, m.version)),
        Some(m) if m.state != "running" => {
            o.run(&["start", &cfg.machine])?;
        }
        Some(_) => {}
    }
    provision::run(o, &cfg.machine, &mac_home(), &cfg.extras, on)
}

pub fn open_window(o: &Orb, machine: &str) -> Result<(), String> {
    if !o.machine(machine)?.is_some_and(|m| m.state == "running") {
        o.run(&["start", machine])?;
    }
    o.script(machine, "systemctl --user start orbgnome-session", &mut |_| {})?;
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        if let Some(id) = find_window(o, machine) {
            return o.run(&["apps", "show", &id.to_string()]).map(drop);
        }
        if Instant::now() > deadline {
            return Err("GNOME did not open a window within 90 s. If Fedora updated mutter, click Set up / Repair (it rebuilds the viewer). Log in the machine: /run/user/<uid>/orbgnome-session.log".into());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

pub fn close_window(o: &Orb, machine: &str) -> Result<(), String> {
    o.script(machine, "systemctl --user stop orbgnome-session", &mut |_| {}).map(drop)
}

pub fn backup_dir() -> PathBuf {
    PathBuf::from(mac_home()).join("orbgnome backups")
}

/// Full copy of the machine to a file (OrbStack pauses the machine meanwhile). Returns the file.
pub fn export(o: &Orb, machine: &str) -> Result<PathBuf, String> {
    let dir = backup_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = Command::new("/bin/date").arg("+%Y%m%d-%H%M%S").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let file = dir.join(format!("{machine}-{stamp}.tar.zst"));
    o.run(&["export", machine, &file.to_string_lossy()])?;
    Ok(file)
}

pub fn delete(o: &Orb, machine: &str) -> Result<(), String> {
    for k in [Kind::Camera, Kind::Mic] {
        if bridge::running(k) {
            let _ = bridge::stop(o, machine, k);
        }
    }
    o.run(&["delete", "-f", machine]).map(drop)
}

pub fn open_path(p: &std::path::Path) {
    let _ = Command::new("/usr/bin/open").arg(p).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip() {
        let c = Config::parse("machine=desk-2\nextras=chrome, bogus ,t3code\n");
        assert_eq!(c, Config { machine: "desk-2".into(), extras: vec!["chrome".into(), "t3code".into()] });
        assert_eq!(Config::parse(&c.to_text()), c);
        assert_eq!(Config::parse("").machine, DEFAULT_MACHINE);
        assert_eq!(Config::parse("machine=rm -rf /").machine, DEFAULT_MACHINE);
    }

    #[test]
    fn machine_names() {
        assert!(valid_machine_name("gnome") && valid_machine_name("og-e2e-1"));
        assert!(!valid_machine_name("") && !valid_machine_name("-x") && !valid_machine_name("A") && !valid_machine_name("a b") && !valid_machine_name("a;b"));
    }
}
