//! What the GUI and the CLI both do: settings, status, and the machine/window operations.
use crate::bridge::{self, Kind};
use crate::orb::{self, Detect, Machine, Orb, Snapshot};
use crate::provision::Desktop;
use crate::{image, provision};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

pub const DEFAULT_MACHINE: &str = "gnome";

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// GNOME or KDE Plasma: each has its own machine (switching the desktop switches to its default machine)
    pub desktop: Desktop,
    pub machine: String,
    pub extras: Vec<String>,
    /// GNOME opens full screen (macOS full screen of OrbStack's window)
    pub immersive: bool,
    /// Linux keyboard layout follows the Mac's (Mac variant of the xkb layout)
    pub keyboard_match: bool,
    /// Cmd as Super in full screen (needs Accessibility, granted by the user)
    pub cmd_capture: bool,
    pub dark: bool,
    pub large_text: bool,
    /// GNOME starts with the machine (systemd user unit enabled)
    pub autostart: bool,
    /// Launch GNOME when the app opens
    pub launch_on_open: bool,
    /// Bridges the user turned on: resumed whenever GNOME opens (after a logout, reboot or machine stop)
    pub camera: bool,
    pub mic: bool,
    /// Text and images copied on the Mac paste in Linux and back (KDE Plasma)
    pub clipboard: bool,
    /// once a day, ask GitHub whether a newer Gnomac exists
    pub update_check: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            desktop: Desktop::Gnome,
            machine: DEFAULT_MACHINE.into(),
            extras: vec![],
            immersive: false,
            keyboard_match: true,
            cmd_capture: true,
            dark: false,
            large_text: false,
            autostart: true,
            launch_on_open: false,
            camera: false,
            mic: false,
            clipboard: true,
            update_check: true,
        }
    }
}

/// Every on/off setting: (settings-file key, `gnomac set` name, field). GUI switch tags are `act::PREF` + index.
pub type Pref = (&'static str, &'static str, fn(&mut Config) -> &mut bool);
pub const PREFS: &[Pref] = &[
    ("immersive", "immersive", |c| &mut c.immersive),
    ("keyboard_match", "keyboard", |c| &mut c.keyboard_match),
    ("cmd_capture", "cmd-capture", |c| &mut c.cmd_capture),
    ("dark", "dark", |c| &mut c.dark),
    ("large_text", "large-text", |c| &mut c.large_text),
    ("autostart", "autostart", |c| &mut c.autostart),
    ("launch_on_open", "launch-on-open", |c| &mut c.launch_on_open),
    ("camera", "camera", |c| &mut c.camera),
    ("mic", "mic", |c| &mut c.mic),
    ("clipboard", "clipboard", |c| &mut c.clipboard),
    ("update_check", "update-check", |c| &mut c.update_check),
];

impl Config {
    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let (k, v) = (k.trim(), v.trim());
            let b = v == "1" || v == "true";
            if let Some(p) = PREFS.iter().find(|p| p.0 == k) {
                *(p.2)(&mut c) = b;
            }
            match k {
                "machine" if valid_machine_name(v) => c.machine = v.into(),
                "desktop" => c.desktop = Desktop::parse(v).unwrap_or(Desktop::Gnome),
                "extras" => c.extras = v.split(',').map(str::trim).filter(|e| provision::EXTRAS.iter().any(|(id, _)| id == e)).map(String::from).collect(),
                _ => {}
            }
        }
        c
    }
    pub fn to_text(&self) -> String {
        let mut c = self.clone();
        let mut t = format!("desktop={}\nmachine={}\nextras={}\n", self.desktop.id(), self.machine, self.extras.join(","));
        for p in PREFS {
            t += &format!("{}={}\n", p.0, if *(p.2)(&mut c) { 1 } else { 0 });
        }
        t
    }
    pub fn get(&self, key: &str) -> bool {
        PREFS.iter().find(|p| p.0 == key).is_some_and(|p| *(p.2)(&mut self.clone()))
    }
    fn path() -> PathBuf {
        bridge::support_dir().join("settings")
    }
    /// GNOMAC_MACHINE and GNOMAC_DESKTOP override the saved machine and desktop (tests).
    pub fn load() -> Config {
        let mut c = Config::parse(&std::fs::read_to_string(Self::path()).unwrap_or_default());
        if let Some(d) = std::env::var("GNOMAC_DESKTOP").ok().and_then(|d| Desktop::parse(&d)) {
            c.desktop = d;
        }
        if let Some(m) = std::env::var("GNOMAC_MACHINE").ok().filter(|m| valid_machine_name(m)) {
            c.machine = m;
        }
        c
    }
    /// Switch to `d` and its machine (the default name; a desktop's machine is never another desktop's).
    pub fn set_desktop(&mut self, d: Desktop) {
        if self.desktop != d {
            self.desktop = d;
            self.machine = d.default_machine().into();
        }
    }
    /// Atomic (temp file + rename: the app's poller reads it every few seconds). A GNOMAC_MACHINE override is never
    /// written: the saved machine stays what it was.
    pub fn save(&self) -> Result<(), String> {
        std::fs::create_dir_all(bridge::support_dir()).map_err(|e| e.to_string())?;
        let mut c = self.clone();
        let saved = || Config::parse(&std::fs::read_to_string(Self::path()).unwrap_or_default());
        if std::env::var("GNOMAC_MACHINE").ok().is_some_and(|m| valid_machine_name(&m)) {
            c.machine = saved().machine;
        }
        if std::env::var("GNOMAC_DESKTOP").ok().and_then(|d| Desktop::parse(&d)).is_some() {
            c.desktop = saved().desktop;
        }
        let tmp = Self::path().with_extension("tmp");
        std::fs::write(&tmp, c.to_text()).and_then(|_| std::fs::rename(&tmp, Self::path())).map_err(|e| e.to_string())
    }
}

/// macOS keyboard layout name -> (xkb layout+variant, readable name). Mac variants keep the symbols where the
/// Mac keyboard prints them. None: unknown layout, Linux keeps its own setting.
pub fn xkb_for_mac_layout(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "Finnish" => ("fi+mac", "Finnish"),
        "Swedish" | "Swedish - Pro" => ("se+mac", "Swedish"),
        "Norwegian" => ("no+mac", "Norwegian"),
        "Danish" => ("dk+mac", "Danish"),
        "German" => ("de+mac", "German"),
        "Austrian" => ("at+mac", "German (Austria)"),
        "Swiss German" => ("ch+de_mac", "Swiss German"),
        "Swiss French" => ("ch+fr_mac", "Swiss French"),
        "French" | "French - Numerical" => ("fr+mac", "French"),
        "Italian" | "Italian - Pro" => ("it+mac", "Italian"),
        "Spanish" | "Spanish - ISO" => ("es", "Spanish"),
        "Portuguese" => ("pt+mac", "Portuguese"),
        "Dutch" => ("nl+mac", "Dutch"),
        "Icelandic" => ("is+mac", "Icelandic"),
        "British" | "British - PC" => ("gb+mac", "British"),
        "U.S." | "ABC" | "US" => ("us+mac", "U.S."),
        _ => return None,
    })
}

/// The Mac's current keyboard layout name, e.g. "Finnish" (from com.apple.keylayout.Finnish).
pub fn mac_layout() -> Option<String> {
    let out = Command::new("/usr/bin/defaults").args(["read", "com.apple.HIToolbox", "AppleCurrentKeyboardLayoutInputSourceID"]).output().ok()?;
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    id.strip_prefix("com.apple.keylayout.").map(|n| n.replace('-', " - ").replace("  ", " "))
}

/// Push the preferences into the machine (live if GNOME runs; immersive applies at the next launch).
pub fn apply_prefs(o: &Orb, cfg: &Config) -> Result<(), String> {
    let b = |x: bool| if x { "1" } else { "0" };
    let xkb = if cfg.keyboard_match { mac_layout().and_then(|n| xkb_for_mac_layout(&n)).map(|(x, _)| x).unwrap_or("") } else { "" };
    let script = format!(
        "P_FULLSCREEN={} P_DARK={} P_XKB={} P_LARGE_TEXT={} P_AUTOSTART={}\n{}",
        // KWin's own full screen leaves a see-through title strip: only without the permission open_window uses
        b(cfg.immersive && !(cfg.desktop == Desktop::Kde && crate::ax::trusted())),
        b(cfg.dark),
        provision::shq(xkb),
        b(cfg.large_text),
        b(cfg.autostart),
        provision::asset(if cfg.desktop == Desktop::Kde { "kde/prefs.sh" } else { "prefs.sh" })
    );
    o.script(&cfg.machine, &script, &mut |_| {}).map(drop)
}

/// "Open Gnomac at login": a LaunchAgent that opens the app bundle.
fn login_plist() -> PathBuf {
    PathBuf::from(mac_home()).join("Library/LaunchAgents/dev.gnomac.login.plist")
}

pub fn login_item() -> bool {
    login_plist().exists()
}

pub fn set_login_item(on: bool) -> Result<(), String> {
    if !on {
        return std::fs::remove_file(login_plist()).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e.to_string()) });
    }
    let bundle = bundle_path().ok_or("run Gnomac from its .app bundle to open it at login")?;
    let p = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>dev.gnomac.login</string>
<key>ProgramArguments</key><array><string>/usr/bin/open</string><string>-a</string><string>{}</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>
"#,
        bundle.display().to_string().replace('&', "&amp;").replace('<', "&lt;")
    );
    std::fs::create_dir_all(login_plist().parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(login_plist(), p).map_err(|e| e.to_string())
}

/// Machine names become hostnames (<name>.orb.local) and appear in shell commands.
pub fn valid_machine_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 63 && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') && !n.starts_with('-')
}

/// The GNOME window's title is this + the machine name (set by guest/gnome-session.sh via the patched viewer).
pub const WINDOW_TITLE: &str = "GNOME — ";

/// The open desktop's window rule (see Desktop::window_rule), for the saved (or overridden) desktop.
pub fn window_title(machine: &str) -> String {
    Config::load().desktop.window_rule(machine)
}

pub fn mac_home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

pub fn log_path() -> PathBuf {
    PathBuf::from(mac_home()).join("Library/Logs/gnomac.log")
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
    pub resources: Option<orb::Resources>,
    pub gnome_version: Option<String>,
    /// mutter was updated after the viewer was built: GNOME won't open until Repair rebuilds it
    pub viewer_stale: bool,
    /// Gnomac version that last finished setting the machine up (None: before 0.1.7, or never)
    pub setup_by: Option<String>,
    /// The Mac's keyboard layout name, e.g. "Finnish"
    pub mac_layout: Option<String>,
    pub login_item: bool,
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
        self.setup.is_some_and(|(d, t)| d == t) && !self.viewer_stale // stale viewer: the main button offers Repair
    }
}

/// Gather everything shown in the window. Never starts a stopped machine (`orb -m` would). `probe`: also look
/// inside a running machine (setup steps, GNOME version); off while an action runs.
pub fn status(cfg: &Config, probe: bool) -> Status {
    let mut s = Status {
        orb: Some(orb::detect()),
        camera: bridge::running(Kind::Camera),
        mic: bridge::running(Kind::Mic),
        mac_layout: mac_layout(),
        login_item: login_item(),
        ..Default::default()
    };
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
    s.resources = o.resources(&cfg.machine).ok();
    // Checked again right before going in: a machine stopped since the listing above would be booted by `orbctl run`.
    if s.running() {
        if probe
            && o.machine(&cfg.machine).ok().flatten().is_some_and(|m| m.state == "running")
            && let Ok(r) = provision::recorded_done(&o, &cfg.machine, cfg.desktop, &cfg.extras)
        {
            s.setup = Some((r.done, r.total));
            (s.gnome_version, s.viewer_stale, s.setup_by) = (r.gnome, r.viewer_stale, r.by);
        }
        s.window = find_window(&o, &cfg.machine).is_some();
    }
    s
}

/// Only our titled window counts: the stock viewer's "Mutter Development Kit" could be another machine's.
pub fn find_window(o: &Orb, machine: &str) -> Option<u64> {
    o.window_ids(&window_title(machine)).ok()?.into_iter().next()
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
            image::new_machine(o, &cfg.machine, &mut |l| on(provision::Event::Line(l)))?;
        }
        Some(m) if m.distro != "fedora" => return Err(format!("machine '{}' exists but is {} {}, not Fedora", m.name, m.distro, m.version)),
        Some(m) if !image::TESTED.contains(&m.version.as_str()) => {
            return Err(format!(
                "machine '{}' runs Fedora {}, which Gnomac hasn't been tested on yet (tested: {})",
                m.name,
                m.version,
                image::TESTED.join(", ")
            ));
        }
        Some(m) if m.state != "running" => {
            o.run(&["start", &cfg.machine])?;
        }
        Some(_) => {}
    }
    provision::run(o, &cfg.machine, cfg.desktop, &mac_home(), &cfg.extras, on)?;
    apply_prefs(o, cfg)
}

/// Turn a bridge on or off and remember it. The app's poller starts/stops the capture (`reconcile_bridges`).
/// A stopped machine is left stopped (`orbctl run` would boot it): the setting is saved and its unit follows at the
/// next open_window.
pub fn set_bridge(o: &Orb, cfg: &mut Config, kind: Kind, on: bool) -> Result<(), String> {
    if o.machine(&cfg.machine)?.is_some_and(|m| m.state == "running") {
        bridge::guest(o, &cfg.machine, kind, on)?;
    }
    match kind {
        Kind::Camera => cfg.camera = on,
        Kind::Mic => cfg.mic = on,
    }
    cfg.save()
}

/// Capture exactly the bridges the saved setting has on, while the machine runs. Called by the app's poller.
pub fn reconcile_bridges(machine_running: bool) {
    let c = Config::load();
    for (k, on) in [(Kind::Camera, c.camera), (Kind::Mic, c.mic)] {
        match (on && machine_running, bridge::running(k)) {
            (true, false) => bridge::capture(&c.machine, k),
            (false, true) => bridge::pause(k),
            _ => {}
        }
    }
}

pub fn stop_machine(o: &Orb, machine: &str) -> Result<(), String> {
    [Kind::Camera, Kind::Mic].into_iter().for_each(bridge::pause); // no capture retrying against a stopped host
    o.run(&["stop", machine]).map(drop)
}

pub fn open_window(o: &Orb, machine: &str) -> Result<(), String> {
    if !o.machine(machine)?.is_some_and(|m| m.state == "running") {
        o.run(&["start", machine])?;
    }
    let cfg = Config { machine: machine.into(), ..Config::load() };
    let unit = |on: bool, k: Kind| format!("systemctl --user {} --now {}\n", if on { "enable" } else { "disable" }, k.unit());
    let viewer = if cfg.desktop == Desktop::Gnome { provision::viewer_current() } else { "true".into() };
    let start = format!(
        "{viewer} || {{ echo VIEWER_STALE; exit 0; }}\nuserbus\nsystemctl --user is-active -q gnomac-session || session_env\n{}{}systemctl --user start gnomac-session",
        unit(cfg.camera, Kind::Camera), // bridges set while the machine was stopped
        unit(cfg.mic, Kind::Mic)
    );
    let out = o.script(machine, &provision::step_script(&start, &mac_home()), &mut |_| {})?;
    if out.contains("VIEWER_STALE") {
        return Err("Fedora updated mutter since GNOME's window viewer was built: click Set up / Repair to rebuild it (about 20 s).".into());
    }
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        if let Some(id) = find_window(o, machine) {
            o.run(&["apps", "show", &id.to_string()])?;
            // Immersive: the viewer opens maximized; real full screen when Gnomac may do it
            if cfg.immersive && crate::ax::trusted() {
                std::thread::sleep(Duration::from_millis(500));
                let _ = crate::ax::fullscreen(&window_title(machine), Some(true));
            }
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err(format!(
                "{} did not open a window within 90 s. If Fedora updated it, click Set up / Repair. Log in the machine: /run/user/<uid>/gnomac-session.log",
                cfg.desktop.name()
            ));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

const UPDATE_SCRIPT: &str = r#"set -euo pipefail
pk() { rpm -q gnome-shell mutter mutter-devkit kwin plasma-workspace mesa-dri-drivers mesa-vulkan-drivers 2>/dev/null | sort; }
# GNOME Software's offline updates need a reboot through a session manager that --devkit doesn't have.
sudo -n dnf5 offline clean >/dev/null 2>&1 || true
B=$(pk)
sudo -n dnf upgrade --refresh -y
flatpak update -y --noninteractive
[ "$B" = "$(pk)" ] || echo GNOMAC_SHELL_CHANGED
"#;

/// Update Fedora and Flatpak apps in the machine (same release: dnf upgrade never moves to Fedora 45), after a
/// `pre-update-*` snapshot (the last 2 are kept), then rerun setup so the viewer and Flatpak's GPU driver follow.
/// Returns a note for the user when GNOME must restart to use the new shell, mutter or Mesa.
pub fn update(o: &Orb, cfg: &Config, on: &mut dyn FnMut(provision::Event)) -> Result<String, String> {
    let name = format!("pre-update-{}", stamp());
    o.run(&["snapshot", "create", &cfg.machine, &name])?;
    let mut old: Vec<String> = o.snapshots(&cfg.machine)?.into_iter().map(|s| s.name).filter(|n| n.starts_with("pre-update-")).collect();
    old.sort();
    for n in &old[..old.len().saturating_sub(2)] {
        o.run(&["snapshot", "delete", &cfg.machine, n])?;
    }
    on(provision::Event::Line(&format!("snapshot {name}")));
    let out = o.script(&cfg.machine, UPDATE_SCRIPT, &mut |l| on(provision::Event::Line(l)))?;
    setup(o, cfg, on).map_err(|e| {
        format!("{e}\nThe machine was saved as snapshot '{name}' before the update: if the desktop no longer opens, restore it (Machine > Snapshots, or `gnomac restore {name}`).")
    })?;
    Ok(if out.contains("GNOMAC_SHELL_CHANGED") && find_window(o, &cfg.machine).is_some() {
        "Updated. The desktop or Mesa changed: close and reopen it to use them.".into()
    } else {
        "Updated.".into()
    })
}

/// Switch the open GNOME window in or out of macOS full screen, live (the viewer toggles on SIGUSR1).
/// Real macOS full screen through Accessibility (OrbStack's own full screen leaves a see-through title strip).
/// Without the Accessibility permission the caller explains how to do it by hand.
pub fn toggle_fullscreen(o: &Orb, machine: &str) -> Result<(), String> {
    let id = find_window(o, machine).ok_or("The desktop is not open")?;
    if !crate::ax::trusted() {
        return Err(NEEDS_AX.into());
    }
    let title = window_title(machine);
    if let Ok(()) = crate::ax::fullscreen(&title, None) {
        return Ok(());
    }
    // Accessibility only sees windows on the current Space: bring GNOME's Space up, then try again.
    o.run(&["apps", "show", &id.to_string()])?;
    let mut r = Err(String::new());
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(300));
        r = crate::ax::fullscreen(&title, None);
        if r.is_ok() {
            break;
        }
    }
    r
}

pub const NEEDS_AX: &str = "needs-accessibility";

pub fn close_window(o: &Orb, machine: &str) -> Result<(), String> {
    o.script(machine, "systemctl --user stop gnomac-session", &mut |_| {}).map(drop)
}

pub fn backup_dir() -> PathBuf {
    PathBuf::from(mac_home()).join("gnomac backups")
}

/// Full copy of the machine to a file (OrbStack pauses the machine meanwhile). Returns the file.
pub fn export(o: &Orb, machine: &str) -> Result<PathBuf, String> {
    let dir = backup_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{machine}-{}.tar.zst", stamp()));
    o.run(&["export", machine, &file.to_string_lossy()])?;
    Ok(file)
}

pub fn delete(o: &Orb, machine: &str) -> Result<(), String> {
    [Kind::Camera, Kind::Mic].into_iter().for_each(bridge::pause);
    o.run(&["delete", "-f", machine]).map(drop)
}

pub const RELEASES: &str = "https://github.com/sscarduzio/gnomac/releases/latest";

/// "0.1.10" > "0.1.9"; a leading "v" is ignored; anything unparsable compares as 0.
pub fn newer(latest: &str, current: &str) -> bool {
    let v = |s: &str| s.trim_start_matches('v').split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    v(latest) > v(current)
}

/// The newest release's version if it is newer than this app. Asks GitHub at most once a day (an anonymous GET of
/// the public releases API, nothing about the user sent); the answer is cached in the support dir.
pub fn available_update() -> Option<String> {
    let cache = bridge::support_dir().join("latest-release");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let cached = std::fs::read_to_string(&cache).unwrap_or_default();
    let (at, tag) = cached.split_once(' ').map(|(a, t)| (a.parse::<u64>().unwrap_or(0), t.trim().to_string())).unwrap_or_default();
    let tag = if now.saturating_sub(at) < 86_400 {
        tag
    } else {
        let out = crate::orb::output_within(
            Command::new("/usr/bin/curl").args(["-fsS", "--max-time", "15", "https://api.github.com/repos/sscarduzio/gnomac/releases/latest"]),
            Duration::from_secs(20),
        )
        .ok()
        .filter(|o| o.status.success())?;
        let json = String::from_utf8_lossy(&out.stdout);
        let t = json.split("\"tag_name\"").nth(1)?.split('"').nth(1)?.to_string();
        let _ = std::fs::write(&cache, format!("{now} {t}\n"));
        t
    };
    newer(&tag, env!("CARGO_PKG_VERSION")).then(|| tag.trim_start_matches('v').to_string())
}

/// `open` with these arguments (a path, a URL, `-R <path>`, ...). Errors are ignored: nothing to do about them.
pub fn open<S: AsRef<std::ffi::OsStr>>(args: impl IntoIterator<Item = S>) {
    let _ = Command::new("/usr/bin/open").args(args).status();
}

/// Gnomac.app, when running from it.
pub fn bundle_path() -> Option<PathBuf> {
    std::env::current_exe().ok()?.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(PathBuf::from)
}

/// Local time as 20261221-185700, for snapshot and backup names.
pub fn stamp() -> String {
    Command::new("/bin/date").arg("+%Y%m%d-%H%M%S").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// One line in ~/Library/Logs/gnomac.log.
pub fn log(line: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log_path()) {
        let _ = writeln!(f, "{line}");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn release_versions_compare() {
        assert!(super::newer("v0.1.10", "0.1.9") && super::newer("0.2.0", "0.1.99") && super::newer("v1.0", "0.9.9"));
        assert!(!super::newer("v0.1.7", "0.1.7") && !super::newer("v0.1.6", "0.1.7") && !super::newer("garbage", "0.1.7"));
    }

    use super::*;

    #[test]
    fn config_roundtrip() {
        let c = Config::parse("machine=desk-2\nextras=chrome, bogus ,t3code\nimmersive=1\nkeyboard_match=0\nmic=1\n");
        assert_eq!(
            c,
            Config {
                machine: "desk-2".into(),
                extras: vec!["chrome".into(), "t3code".into()],
                immersive: true,
                keyboard_match: false,
                mic: true,
                ..Config::default()
            }
        );
        assert_eq!(Config::parse(&c.to_text()), c);
        assert_eq!(Config::parse("").machine, DEFAULT_MACHINE);
        assert_eq!(Config::parse("machine=rm -rf /").machine, DEFAULT_MACHINE);
    }

    #[test]
    fn keyboard_map() {
        assert_eq!(xkb_for_mac_layout("Finnish"), Some(("fi+mac", "Finnish")));
        assert_eq!(xkb_for_mac_layout("U.S.").unwrap().0, "us+mac");
        assert_eq!(xkb_for_mac_layout("Klingon"), None);
        // every mapped layout must exist in xkb (Fedora 44 evdev.lst has these Mac variants)
        for n in ["Swiss German", "Swiss French", "Spanish", "British"] {
            assert!(xkb_for_mac_layout(n).is_some());
        }
    }

    #[test]
    fn machine_names() {
        assert!(valid_machine_name("gnome") && valid_machine_name("gnomac-e2e-1"));
        assert!(!valid_machine_name("") && !valid_machine_name("-x") && !valid_machine_name("A") && !valid_machine_name("a b") && !valid_machine_name("a;b"));
    }
}
