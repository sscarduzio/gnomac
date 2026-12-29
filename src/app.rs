//! What the GUI and the CLI both do: settings, status, and the machine/window operations.
use crate::bridge::{self, Kind};
use crate::provision::{Desktop, Recorded};
use crate::vm::{self, Machine, Snapshot, Vm};
use crate::{first, provision};
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// GNOME or KDE Plasma: each has its own machine
    pub desktop: Desktop,
    /// each desktop's machine, in the order of provision::DESKTOPS (`machine()` is the current one's)
    pub machines: [String; provision::DESKTOPS.len()],
    /// the optional apps for machines not set up yet (a set-up machine's own record says what it has)
    pub extras: Vec<String>,
    /// The desktop opens in macOS full screen
    pub immersive: bool,
    /// Linux keyboard layout follows the Mac's (Mac variant of the xkb layout)
    pub keyboard_match: bool,
    pub dark: bool,
    pub large_text: bool,
    /// Launch the desktop when the app opens
    pub launch_on_open: bool,
    /// Bridges the user turned on: resumed whenever the desktop opens (after a logout, reboot or machine stop)
    pub camera: bool,
    pub mic: bool,
    /// Phone passkeys: Linux Chrome hears the passkey advertisements the Mac hears
    pub passkey: bool,
    /// Text and images copied on the Mac paste in Linux and back
    pub clipboard: bool,
    /// once a day, ask GitHub whether a newer Gnomac exists
    pub update_check: bool,
    /// The in-guest preferences (keys) the user has switched, ever: a machine without a record gets these, and keeps
    /// its own for the rest (guest/pref.sh)
    pub switched: Vec<&'static str>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            desktop: Desktop::Gnome,
            machines: provision::DESKTOPS.map(|d| d.default_machine().into()),
            extras: vec![],
            immersive: false,
            keyboard_match: true,
            dark: false,
            large_text: false,
            launch_on_open: false,
            camera: false,
            mic: false,
            passkey: false,
            clipboard: true,
            update_check: true,
            switched: vec![],
        }
    }
}

/// Every on/off setting: GUI switch tags are `act::PREF` + index.
pub struct Pref {
    /// in the settings file
    pub key: &'static str,
    /// for `gnomac set`
    pub cli: &'static str,
    pub field: fn(&mut Config) -> &mut bool,
    /// applied inside the machine by prefs.sh, live while the desktop runs
    pub in_guest: bool,
}
const fn pref(key: &'static str, cli: &'static str, in_guest: bool, field: fn(&mut Config) -> &mut bool) -> Pref {
    Pref { key, cli, field, in_guest }
}
pub const PREFS: &[Pref] = &[
    pref("immersive", "immersive", false, |c| &mut c.immersive),
    pref("keyboard_match", "keyboard", true, |c| &mut c.keyboard_match),
    pref("dark", "dark", true, |c| &mut c.dark),
    pref("large_text", "large-text", true, |c| &mut c.large_text),
    pref("launch_on_open", "launch-on-open", false, |c| &mut c.launch_on_open),
    pref("camera", "camera", false, |c| &mut c.camera),
    pref("mic", "mic", false, |c| &mut c.mic),
    pref("passkey", "passkey", false, |c| &mut c.passkey),
    pref("clipboard", "clipboard", false, |c| &mut c.clipboard),
    pref("update_check", "update-check", false, |c| &mut c.update_check),
];

/// GNOMAC_DESKTOP and GNOMAC_MACHINE: this run's desktop and machine, never saved (tests, second machines).
#[derive(Default)]
struct Overrides {
    desktop: Option<Desktop>,
    machine: Option<String>,
}

impl Overrides {
    fn from_env() -> Self {
        let var = |k| std::env::var(k).ok();
        Overrides { desktop: var("GNOMAC_DESKTOP").and_then(|d| Desktop::parse(&d)), machine: var("GNOMAC_MACHINE").filter(|m| valid_machine_name(m)) }
    }
    /// The settings as this run sees them.
    fn over(&self, mut c: Config) -> Config {
        c.set(self.desktop.unwrap_or(c.desktop), self.machine.as_deref());
        c
    }
    /// What to write for `c`: overridden values stay as they are on disk.
    fn without(&self, mut c: Config, disk: Config) -> Config {
        if self.machine.is_some() || self.desktop.is_some() {
            c.desktop = disk.desktop;
        }
        if self.machine.is_some() {
            c.machines = disk.machines;
        }
        c
    }
}

impl Config {
    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        // "machine" is the current desktop's (all that Gnomac before 0.2.1 wrote); "machine.<desktop>" each one's
        let mut current = None;
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let (k, v) = (k.trim(), v.trim());
            if let Some(p) = PREFS.iter().find(|p| p.key == k) {
                *(p.field)(&mut c) = v == "1" || v == "true";
            }
            match k {
                "machine" if valid_machine_name(v) => current = Some(v),
                "desktop" => c.desktop = Desktop::parse(v).unwrap_or(Desktop::Gnome),
                "extras" => c.extras = v.split(',').map(str::trim).filter(|e| provision::EXTRAS.iter().any(|(id, _)| id == e)).map(String::from).collect(),
                "switched" => c.switched = PREFS.iter().map(|p| p.key).filter(|k| v.split(',').any(|s| s.trim() == *k)).collect(),
                _ => {
                    if let Some(d) = k.strip_prefix("machine.").and_then(Desktop::parse).filter(|_| valid_machine_name(v)) {
                        c.machines[d as usize] = v.into();
                    }
                }
            }
        }
        c.set(c.desktop, current);
        c
    }
    pub fn to_text(&self) -> String {
        let mut t = format!("desktop={}\nmachine={}\n", self.desktop.id(), self.machine());
        provision::DESKTOPS.iter().for_each(|d| t += &format!("machine.{}={}\n", d.id(), self.machines[*d as usize]));
        t += &format!("extras={}\n", self.extras.join(","));
        t += &format!("switched={}\n", self.switched.join(","));
        PREFS.iter().for_each(|p| t += &format!("{}={}\n", p.key, u8::from(self.get(p.key))));
        t
    }
    pub fn get(&self, key: &str) -> bool {
        PREFS.iter().find(|p| p.key == key).is_some_and(|p| *(p.field)(&mut self.clone()))
    }
    /// The current desktop's machine.
    pub fn machine(&self) -> &str {
        &self.machines[self.desktop as usize]
    }
    fn set(&mut self, d: Desktop, machine: Option<&str>) {
        self.desktop = d;
        if let Some(m) = machine {
            self.machines[d as usize] = m.into();
        }
    }
    /// Switch to `d` and its machine.
    pub fn set_desktop(&mut self, d: Desktop) {
        self.set(d, Overrides::from_env().machine.as_deref());
    }
    fn path() -> PathBuf {
        bridge::support_dir().join("settings")
    }
    fn read(path: &Path) -> Config {
        Config::parse(&std::fs::read_to_string(path).unwrap_or_default())
    }
    pub fn load() -> Config {
        Overrides::from_env().over(Self::read(&Self::path()))
    }
    /// Want an optional app or not, with what must come or go with it.
    pub fn choose_extra(&mut self, id: &str, install: bool) {
        provision::choose(&mut self.extras, id, install);
    }
    /// Change the saved settings: read again right before writing (the app and `gnomac set` both write them), and
    /// written atomically (the app's poller reads them every few seconds). Returns the settings now in force.
    pub fn update(change: impl FnOnce(&mut Config)) -> Result<Config, String> {
        Self::update_file(&Self::path(), &Overrides::from_env(), change)
    }
    fn update_file(path: &Path, env: &Overrides, change: impl FnOnce(&mut Config)) -> Result<Config, String> {
        static WRITING: Mutex<()> = Mutex::new(());
        let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let disk = Self::read(path);
        let mut c = env.over(disk.clone());
        change(&mut c);
        let new = PREFS.iter().filter(|p| p.in_guest && c.get(p.key) != disk.get(p.key) && !c.switched.contains(&p.key)).map(|p| p.key);
        let new: Vec<_> = new.collect();
        c.switched.extend(new);
        let text = env.without(c.clone(), disk).to_text();
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| format!("settings not saved: {e}"))?;
        Ok(c)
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

/// The script that applies the preferences that changed since the last time (guest/pref.sh), `now` in any case.
fn prefs_script(cfg: &Config, now: &str) -> String {
    let b = |x: bool| if x { "1" } else { "0" };
    let xkb = if cfg.keyboard_match { mac_layout().and_then(|n| xkb_for_mac_layout(&n)).map(|(x, _)| x).unwrap_or("") } else { "" };
    format!(
        "P_FULLSCREEN=0 P_AUTOSTART=0 P_DARK={} P_XKB={} P_LARGE_TEXT={} P_NOW={now} P_SWITCHED={}\n{}\n{}",
        b(cfg.dark),
        provision::shq(xkb),
        b(cfg.large_text),
        provision::shq(&cfg.switched.join(" ")),
        provision::asset("pref.sh"),
        provision::asset(cfg.desktop.prefs())
    )
}

/// Push the preferences into the running machine, live while the desktop runs. `now`: the one just switched, or "".
pub fn apply_prefs(o: &Vm, cfg: &Config, now: &str) -> Result<(), String> {
    o.peek(cfg.machine(), &prefs_script(cfg, now), vm::SLOW).map(drop)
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

/// Machine names are folders on the Mac and appear in shell commands.
pub fn valid_machine_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 63 && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') && !n.starts_with('-')
}

pub fn mac_home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

pub fn log_path() -> PathBuf {
    if std::env::var_os("GNOMAC_SUPPORT_DIR").is_some() {
        return bridge::support_dir().join("gnomac.log"); // tests don't write into the user's
    }
    PathBuf::from(mac_home()).join("Library/Logs/gnomac.log")
}

/// What the window shows. `None` where a question went unanswered means "unknown", never "no".
#[derive(Debug, Clone, Default)]
pub struct Status {
    /// the machine this is about: dropped when the settings name another one
    pub about: String,
    /// the part of Gnomac that runs Linux, or why it can't
    pub vm: Option<Result<Vm, String>>,
    /// None: it doesn't exist, or (with `error`) unknown
    pub machine: Option<Machine>,
    /// What setup recorded in the machine. None: not running, or unknown.
    pub setup: Option<Recorded>,
    pub snapshots: Option<Vec<Snapshot>>,
    pub resources: Option<vm::Resources>,
    /// The Mac's keyboard layout name, e.g. "Finnish"
    pub mac_layout: Option<String>,
    pub login_item: bool,
    /// a setup or update of this machine runs, here or in another Gnomac (the app, or `gnomac` in a terminal)
    pub locked: bool,
    /// what could not be asked, and why
    pub error: Option<String>,
}

impl Status {
    pub fn vm(&self) -> Option<Vm> {
        self.vm.clone()?.ok()
    }
    pub fn running(&self) -> bool {
        self.machine.as_ref().is_some_and(Machine::running)
    }
    /// Nobody could say whether the machine exists.
    pub fn unknown(&self) -> bool {
        self.machine.is_none() && self.error.is_some()
    }
    /// The machine runs and is set up.
    pub fn installed(&self) -> bool {
        self.setup.as_ref().is_some_and(|r| r.installed)
    }
    pub fn viewer_stale(&self) -> bool {
        self.setup.as_ref().is_some_and(|r| r.viewer_stale)
    }
}

/// Gather everything shown in the window. Never starts a stopped machine. `probe`: also look inside a running machine
/// (setup steps, the desktop's version); off while an action runs.
pub fn status(cfg: &Config, probe: bool) -> Status {
    let m = cfg.machine();
    let mut s =
        Status { about: m.into(), vm: Some(vm::require()), mac_layout: mac_layout(), login_item: login_item(), locked: setup_running(m), ..Default::default() };
    let Some(o) = s.vm() else { return s };
    match o.machine(m) {
        Ok(m) => s.machine = m,
        Err(e) => {
            s.error = Some(e);
            return s;
        }
    }
    if s.machine.is_none() {
        return s;
    }
    let mut keep = |e: String| s.error = Some(e);
    s.snapshots = o.snapshots(m).map_err(&mut keep).ok();
    s.resources = o.resources(m).map_err(&mut keep).ok();
    if s.machine.as_ref().is_some_and(Machine::running) && probe && !s.locked {
        s.setup = provision::recorded(&o, m, cfg.desktop, &cfg.extras, vm::QUICK).map_err(&mut keep).ok();
    }
    s
}

/// Start Linux, in its window, in full screen with Immersive Mode.
pub fn boot(o: &Vm, cfg: &Config) -> Result<(), String> {
    o.start_in(cfg.machine(), cfg.immersive)
}

/// Bring the desktop's window to the front. macOS lets only the app in front do that. (GNOMAC_BACKGROUND: tests take nobody's
/// keyboard.) False: there is no window yet.
pub fn show_window(o: &Vm, machine: &str) -> bool {
    let app = o.pid(machine).and_then(NSRunningApplication::runningApplicationWithProcessIdentifier);
    app.is_some_and(|a| background() || a.activateWithOptions(NSApplicationActivationOptions::empty()))
}

/// The same for a window that is about to open: Linux takes some seconds more than its window.
pub fn show_soon(o: &Vm, machine: &str) {
    let (o, m) = (o.clone(), machine.to_string());
    std::thread::spawn(move || {
        (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            show_window(&o, &m)
        })
    });
}

pub fn background() -> bool {
    std::env::var_os("GNOMAC_BACKGROUND").is_some()
}

/// The one folder of the Mac that Linux sees, at the same path. (GNOMAC_SHARE: in tests)
pub fn shared_dir() -> PathBuf {
    std::env::var_os("GNOMAC_SHARE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(mac_home()).join("Gnomac"))
}

fn lock_file(machine: &str) -> PathBuf {
    bridge::support_dir().join(format!("setup-{machine}.lock"))
}

/// Held while a machine is set up or updated, by the app or `gnomac` in a terminal: the other one waits its turn.
fn lock_setup(machine: &str) -> Result<std::fs::File, String> {
    std::fs::create_dir_all(bridge::support_dir()).map_err(|e| e.to_string())?;
    let f = std::fs::File::create(lock_file(machine)).map_err(|e| e.to_string())?;
    for _ in 0..10 {
        if f.try_lock().is_ok() {
            return Ok(f);
        }
        std::thread::sleep(Duration::from_millis(100)); // maybe only setup_running looking
    }
    Err(format!("another Gnomac is setting up or updating '{machine}': wait until it is done"))
}

pub fn setup_running(machine: &str) -> bool {
    std::fs::File::open(lock_file(machine)).is_ok_and(|f| matches!(f.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock)))
}

/// Create the machine if needed, then provision it. `on` gets progress events.
pub fn setup(o: &Vm, cfg: &Config, on: &mut dyn FnMut(provision::Event)) -> Result<provision::Done, String> {
    let _held = lock_setup(cfg.machine())?;
    setup_locked(o, cfg, on)
}

fn setup_locked(o: &Vm, cfg: &Config, on: &mut dyn FnMut(provision::Event)) -> Result<provision::Done, String> {
    let machine = cfg.machine();
    match o.machine(machine)? {
        None => {
            CANCEL.store(false, SeqCst);
            first::new_machine(o, machine, cfg.desktop, &CANCEL, &mut |l| on(provision::Event::Making(l)))?;
        }
        Some(m) => {
            first::refuse(&m, cfg.desktop)?;
            o.start(machine)?;
        }
    }
    let done = provision::run(o, machine, cfg.desktop, &shared_dir().to_string_lossy(), &cfg.extras, on)?;
    apply_prefs(o, cfg, "")?;
    // a new machine started without a desktop
    o.exec(machine, true, &["systemctl", "start", DESKTOP_UNIT], b"", vm::SLOW)?;
    Ok(done)
}

/// Set: a new machine's download and unpacking stop, and nothing of it stays.
pub static CANCEL: AtomicBool = AtomicBool::new(false);
/// Linux's service that is the desktop; the engine starts it with Linux.
const DESKTOP_UNIT: &str = "desk";

/// Remove optional apps, then install others: how each went. For a machine not set up yet it is a choice, followed at setup:
/// no outcomes then.
pub fn set_extras(
    o: &Vm,
    remove: &[&str],
    install: &[&str],
    on: &mut dyn FnMut(provision::Event),
) -> Result<(Vec<provision::Outcome>, Vec<provision::Outcome>), String> {
    let cfg = Config::load();
    let m = cfg.machine();
    if let Some(there) = o.machine(m)? {
        let _held = lock_setup(m)?;
        if !there.running() {
            boot(o, &cfg)?;
        }
        if provision::recorded(o, m, cfg.desktop, &[], vm::SLOW)?.installed {
            let mut change = |ids: &[&str], install| match ids {
                [] => Ok(vec![]),
                _ => provision::set_extras(o, m, cfg.desktop, &shared_dir().to_string_lossy(), ids, install, on),
            };
            return Ok((change(remove, false)?, change(install, true)?));
        }
    }
    Config::update(|c| {
        remove.iter().for_each(|id| c.choose_extra(id, false));
        install.iter().for_each(|id| c.choose_extra(id, true));
    })
    .map(|_| Default::default())
}

/// Turn a bridge on or off and remember it. The app's poller starts/stops the capture (`reconcile_bridges`).
/// A stopped machine is left stopped: the setting is saved and its unit follows at the next open_window.
pub fn set_bridge(o: &Vm, cfg: &Config, kind: Kind, on: bool) -> Result<(), String> {
    if o.running(cfg.machine())? {
        bridge::guest(o, cfg.machine(), kind, on)?;
        if kind == Kind::Camera && on && !cfg.camera {
            bridge::ask_again(o, cfg.machine());
        }
    }
    Config::update(|c| {
        *match kind {
            Kind::Camera => &mut c.camera,
            Kind::Mic => &mut c.mic,
            Kind::Passkey => &mut c.passkey,
        } = on
    })
    .map(drop)
}

/// Capture exactly the bridges the saved setting has on, into the current machine, while it runs. Called by the app's
/// poller. `busy`: an action runs (it may be stopping the machine): nothing new is started.
pub fn reconcile_bridges(cfg: &Config, machine_running: bool, busy: bool) {
    for (k, on) in [(Kind::Camera, cfg.camera), (Kind::Mic, cfg.mic), (Kind::Passkey, cfg.passkey)] {
        let want = on && machine_running;
        let current = bridge::capturing(k);
        if current.as_deref().is_some_and(|m| !want || m != cfg.machine() || bridge::state(k) == bridge::State::Refused) {
            bridge::pause(k);
        }
        if want && !busy && bridge::capturing(k).is_none() {
            bridge::capture(cfg.machine(), k);
        }
    }
}

fn pause_bridges() {
    Kind::ALL.into_iter().for_each(bridge::pause); // no capture retrying against a stopped host
}

pub fn stop_machine(o: &Vm, machine: &str) -> Result<(), String> {
    pause_bridges();
    o.stop(machine).inspect_err(|_| {
        show_window(o, machine); // with the question
    })
}

/// Start Linux if it is off, bring what was changed meanwhile in line, and show its window.
pub fn open_window(o: &Vm, cfg: &Config) -> Result<(), String> {
    let machine = cfg.machine();
    show_soon(o, machine);
    boot(o, cfg)?;
    provision::refuse_other_desktop(o, machine, cfg.desktop)?;
    // an older Gnomac's machine, its upgrade put off, may not have them all: it opens all the same
    let unit = |on: bool, k: Kind| format!("systemctl --user {} --now {} || true\n", if on { "enable" } else { "disable" }, k.unit());
    // The preferences changed since they were last applied (the machine was off, or the other desktop selected) and the bridges.
    // The desktop runs already, unless someone stopped it
    let script = format!(
        "userbus\n(set +e; trap - ERR\n{}\n)\n{}{}{}sudo -n systemctl start {DESKTOP_UNIT}",
        prefs_script(cfg, ""),
        unit(cfg.camera, Kind::Camera),
        unit(cfg.mic, Kind::Mic),
        unit(cfg.passkey, Kind::Passkey)
    );
    o.script_within(machine, &provision::step_script(&script, &shared_dir().to_string_lossy()), Some(vm::SLOW), &mut |_| {}).map(drop)
}

// rpm -q fails when one of the packages isn't installed: each desktop has only its own
const UPDATE_SCRIPT: &str = r#"set -euo pipefail
pk() { { rpm -q gnome-shell mutter mutter-devkit kwin plasma-workspace mesa-dri-drivers mesa-vulkan-drivers 2>/dev/null || true; } | sort; }
# no update of GNOME Software's own at the next start, on top of this one
sudo -n dnf5 offline clean >/dev/null 2>&1 || true
B=$(pk)
# GNOME can't open without a viewer built for its mutter: build the new one first, or leave GNOME as it is this time
V=/opt/gnomac/mdk/mutter-devkit HOLD=
if [ -x $V ]; then
  NEW=$(sudo -n dnf -q repoquery --refresh --upgrades --latest-limit=1 --qf '%{version}-%{release}\n' mutter-devkit | tail -1)
  if [ -n "$NEW" ] && ! sudo -n bash /opt/gnomac/mdk/build.sh "$NEW"; then HOLD='--exclude=mutter*,gnome-shell*'; echo GNOMAC_GNOME_HELD; fi
fi
sudo -n dnf upgrade --refresh -y $HOLD
if [ -x $V.next ] && [ "$(cat $V.next.version)" = "$(rpm -q --qf '%{VERSION}-%{RELEASE}' mutter-devkit)" ]; then
  sudo -n mv $V.next $V; sudo -n mv $V.next.version $V.version
fi
flatpak update -y --noninteractive || echo GNOMAC_FLATPAK_FAILED
[ "$B" = "$(pk)" ] || echo GNOMAC_SHELL_CHANGED
"#;

/// Omarchy's own: packages, its migrations. Nobody is there to answer questions.
const OMARCHY_UPDATE: &str = r#"set -euo pipefail
pk() { pacman -Q hyprland aquamarine quickshell omarchy-dev mesa vulkan-virtio 2>/dev/null || true; }
B=$(pk)
bash -lc 'omarchy-update -y' </dev/null
[ "$B" = "$(pk)" ] || echo GNOMAC_SHELL_CHANGED
"#;

/// Update Fedora and Flatpak apps in the machine (same release: dnf upgrade never moves to the next Fedora), after a
/// `pre-update-*` snapshot, for which Linux shuts down, then rerun setup so the viewer and Flatpak's GPU driver follow. Once that worked, only
/// the last 2 of those snapshots are kept. Returns what the user should know.
pub fn update(o: &Vm, cfg: &Config, on: &mut dyn FnMut(provision::Event)) -> Result<String, String> {
    let machine = cfg.machine();
    let _held = lock_setup(machine)?;
    stop_machine(o, machine)?;
    let name = o.snapshot(machine, Some(&format!("pre-update-{}", stamp())))?;
    boot(o, cfg)?;
    provision::refuse_other_desktop(o, machine, cfg.desktop)?;
    on(provision::Event::Line(&format!("snapshot {name}")));
    let hint = |e: String| {
        format!(
            "{e}\nThe machine was saved as snapshot '{name}' before the update: if the desktop no longer opens, restore it (Machine > Snapshots, or `gnomac restore {name}`)."
        )
    };
    if cfg.desktop.has_viewer() {
        provision::refresh_files(o, machine, cfg.desktop)?;
    }
    let out = o.script(machine, if cfg.desktop.on_fedora() { UPDATE_SCRIPT } else { OMARCHY_UPDATE }, &mut |l| on(provision::Event::Line(l))).map_err(hint)?;
    let done = setup_locked(o, cfg, on).map_err(hint)?;
    for n in old_updates(o.snapshots(machine).unwrap_or_default().into_iter().map(|s| s.name).collect()) {
        if let Err(e) = o.delete_snapshot(machine, &n) {
            on(provision::Event::Line(&format!("snapshot {n} not deleted: {e}")));
        }
    }
    let mut note = vec!["Updated.".to_string()];
    if out.contains("GNOMAC_FLATPAK_FAILED") {
        note.push("Some Flatpak apps could not be updated (details in the log).".into());
    }
    if out.contains("GNOMAC_GNOME_HELD") {
        note.push(
            "GNOME itself was left at its version: Gnomac can't build its window viewer for the new one yet (details in the log). The next update tries again."
                .into(),
        );
    }
    note.extend(done.warnings);
    if done.reopen || out.contains("GNOMAC_SHELL_CHANGED") {
        note.push("Restart Linux to use what changed.".into());
    }
    Ok(note.join(" "))
}

/// The pre-update snapshots to delete: all but the last 2.
fn old_updates(mut names: Vec<String>) -> Vec<String> {
    names.retain(|n| n.starts_with("pre-update-"));
    names.sort();
    names.truncate(names.len().saturating_sub(2));
    names
}

/// Switch the open desktop's window in or out of macOS full screen.
pub fn toggle_fullscreen(o: &Vm, cfg: &Config) -> Result<(), String> {
    if !o.running(cfg.machine())? {
        return Err("The desktop is not open".into());
    }
    show_window(o, cfg.machine());
    o.tell(cfg.machine(), "full")
}

/// Put a snapshot back; Linux is off afterwards. Returns the name of the snapshot that keeps what was replaced.
pub fn restore(o: &Vm, machine: &str, snapshot: &str) -> Result<String, String> {
    stop_machine(o, machine)?;
    bridge::forget_token(machine); // the snapshot may hold an older one
    o.restore(machine, snapshot)
}

pub fn delete(o: &Vm, machine: &str) -> Result<(), String> {
    stop_machine(o, machine)?;
    bridge::forget_token(machine); // a new machine with this name makes its own
    o.delete(machine)?;
    let _ = std::fs::remove_file(lock_file(machine));
    Ok(())
}

/// A snapshot of the disk needs Linux off: it shuts down for it and comes back.
pub fn snapshot(o: &Vm, cfg: &Config, name: Option<&str>) -> Result<String, String> {
    let was = o.running(cfg.machine())?;
    stop_machine(o, cfg.machine())?;
    let name = o.snapshot(cfg.machine(), name);
    if was {
        boot(o, cfg)?;
    }
    name
}

pub const RELEASES: &str = "https://github.com/sscarduzio/gnomac/releases/latest";

/// "0.1.10" > "0.1.9"; a leading "v" is ignored; anything unparsable compares as 0.
pub fn newer(latest: &str, current: &str) -> bool {
    let v = |s: &str| s.trim_start_matches('v').split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    v(latest) > v(current)
}

/// The newest release's version if it is newer than this app, from the last answer; asks GitHub again when that is a
/// day old (after a failure: an hour), on its own thread. An anonymous GET of the public releases API, nothing about
/// the user sent.
pub fn available_update() -> Option<String> {
    static ASKED: AtomicU64 = AtomicU64::new(0); // this run's last try, in case the answer can't be written
    let cache = bridge::support_dir().join("latest-release");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let (at, tag) = parse_release_cache(&std::fs::read_to_string(&cache).unwrap_or_default());
    if now.saturating_sub(at) >= DAY && now.saturating_sub(ASKED.load(SeqCst)) >= RETRY {
        ASKED.store(now, SeqCst);
        let old = tag.clone();
        std::thread::spawn(move || {
            let _ = std::fs::write(&cache, release_cache(now, latest_release(), &old));
        });
    }
    newer(&tag, env!("CARGO_PKG_VERSION")).then(|| tag.trim_start_matches('v').to_string())
}

const DAY: u64 = 86_400;
const RETRY: u64 = 3_600;

/// What to remember of an answer; without one, the old tag, due again in an hour.
fn release_cache(now: u64, answer: Option<String>, old: &str) -> String {
    match answer {
        Some(t) => format!("{now} {t}\n"),
        None => format!("{} {old}\n", now - DAY + RETRY),
    }
}

/// "<when asked, epoch seconds> <tag>"
fn parse_release_cache(text: &str) -> (u64, String) {
    text.split_once(' ').map(|(a, t)| (a.parse().unwrap_or(0), t.trim().to_string())).unwrap_or_default()
}

fn latest_release() -> Option<String> {
    let mut curl = Command::new("/usr/bin/curl");
    curl.args(["-fsS", "--max-time", "15", "https://api.github.com/repos/sscarduzio/gnomac/releases/latest"]);
    let out = vm::output_within(&mut curl, Duration::from_secs(20)).ok().filter(|o| o.status.success())?;
    parse_tag(&String::from_utf8_lossy(&out.stdout))
}

fn parse_tag(json: &str) -> Option<String> {
    json.split("\"tag_name\"").nth(1)?.split('"').nth(1).map(String::from)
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

/// One line in the log.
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
                machines: ["desk-2".into(), "gnomac-kde".into(), "gnomac-omarchy".into()],
                extras: vec!["chrome".into(), "t3code".into()],
                immersive: true,
                keyboard_match: false,
                mic: true,
                ..Config::default()
            }
        );
        assert_eq!(Config::parse(&c.to_text()), c);
        assert_eq!(Config::parse("").machine(), "gnome");
        assert_eq!(Config::parse("machine=rm -rf /").machine(), "gnome");
    }

    #[test]
    fn each_desktop_keeps_its_machine() {
        // a 0.2.0 file: "machine" is the current desktop's
        let mut c = Config::parse("machine=plasma-1\ndesktop=kde\n");
        assert_eq!((c.machine(), c.machines[0].as_str()), ("plasma-1", "gnome"));
        // GNOME -> KDE -> GNOME with a custom name, through the file
        let mut g = Config::parse("machine=desk\n");
        g.set(Desktop::Kde, None);
        assert_eq!(g.machine(), "gnomac-kde");
        g = Config::parse(&g.to_text());
        g.set(Desktop::Gnome, None);
        assert_eq!(g.machine(), "desk");
        c.set(Desktop::Kde, Some("x"));
        assert_eq!(Config::parse(&c.to_text()), c);
    }

    #[test]
    fn overrides_are_used_but_not_saved() {
        let disk = || Config::parse("machine=desk\n");
        let env = |d: Option<&str>, m: Option<&str>| Overrides { desktop: d.and_then(Desktop::parse), machine: m.map(String::from) };
        // the desktop alone: its own machine, not the saved GNOME one
        let e = env(Some("kde"), None);
        let mut c = e.over(disk());
        assert_eq!((c.desktop, c.machine()), (Desktop::Kde, "gnomac-kde"));
        c.dark = true;
        let w = e.without(c, disk());
        assert_eq!((w.desktop, w.machine(), w.dark), (Desktop::Gnome, "desk", true));
        // GNOMAC_MACHINE=x gnomac setup --desktop kde: x runs Plasma, the saved pairing stays
        let e = env(None, Some("x"));
        let mut c = e.over(disk());
        assert_eq!((c.desktop, c.machine()), (Desktop::Gnome, "x"));
        c.set(Desktop::Kde, e.machine.as_deref());
        assert_eq!((c.desktop, c.machine()), (Desktop::Kde, "x"));
        assert_eq!(e.without(c, disk()), disk());
    }

    #[test]
    fn update_script_survives_the_other_desktop_s_packages_missing() {
        // rpm -q as on a GNOME machine: prints what is installed, fails for the rest
        let stub = "rpm() { echo gnome-shell-51; return 1; }; sudo() { echo \"$2 $3\"; }; flatpak() { false; }\n";
        let out = Command::new("bash").arg("-c").arg(format!("{stub}{UPDATE_SCRIPT}")).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && text.contains("dnf upgrade") && text.contains("GNOMAC_FLATPAK_FAILED"), "{text}");
        assert!(!text.contains("GNOMAC_SHELL_CHANGED"));
    }

    #[test]
    fn whatsapp_brings_chrome_and_goes_with_it() {
        let mut c = Config::default();
        c.choose_extra("whatsapp", true);
        assert_eq!(c.extras, ["chrome", "whatsapp"]);
        c.choose_extra("telegram", true);
        c.choose_extra("whatsapp", false);
        assert_eq!(c.extras, ["chrome", "telegram"]);
        c.choose_extra("whatsapp", true);
        c.choose_extra("chrome", false);
        assert_eq!(c.extras, ["telegram"]);
    }

    #[test]
    fn keeps_the_last_two_update_snapshots() {
        let names = ["pre-update-3", "mine", "pre-update-1", "pre-update-2"].map(String::from).to_vec();
        assert_eq!(old_updates(names), ["pre-update-1"]);
        assert!(old_updates(vec!["pre-update-1".into(), "mine".into()]).is_empty());
    }

    #[test]
    fn one_setup_at_a_time() {
        let m = format!("lock-test-{}", std::process::id());
        assert!(!setup_running(&m));
        let held = lock_setup(&m).unwrap();
        assert!(setup_running(&m) && lock_setup(&m).is_err());
        drop(held);
        // a program another test starts just now holds a copy of the file until it runs
        assert!(
            (0..50).any(|_| !setup_running(&m) || {
                std::thread::sleep(Duration::from_millis(20));
                false
            }) && lock_setup(&m).is_ok()
        );
        let _ = std::fs::remove_file(lock_file(&m));
    }

    #[test]
    fn preference_scripts_parse() {
        for d in provision::DESKTOPS {
            assert!(provision::bash_syntax_ok(&prefs_script(&Config { desktop: d, ..Config::default() }, "dark")));
        }
    }

    /// Runs the preference script as a machine would, with stubs that note what gets changed. Returns those lines.
    fn apply_in(home: &Path, cfg: &Config, now: &str) -> String {
        run_prefs(home, &prefs_script(cfg, now), "default")
    }

    /// `panel`: the Plasma style in the machine's settings
    fn run_prefs(home: &Path, script: &str, panel: &str) -> String {
        let stubs = "pgrep() { false; }; dbus-send() { :; }; kreadconfig6() { case $* in *plasmarc*) echo $PANEL;; esac; }
            dbus-run-session() { echo \"SET $*\"; }; kwriteconfig6() { echo \"SET $*\"; }
            plasma-apply-colorscheme() { echo \"SET $*\" >&2; }; XDG_RUNTIME_DIR=/x
            systemctl() { [ \"$2\" = is-active ] && [ \"$4\" = gnomac-session ]; }\n";
        let mut c = Command::new("/bin/bash");
        let out = c.arg("-c").arg(format!("exec 2>&1; {stubs}{script}")).env("HOME", home).env("PANEL", panel).output().unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    #[test]
    fn only_changed_preferences_are_applied() {
        for (desktop, dark, text) in [(Desktop::Gnome, "color-scheme", "text-scaling-factor"), (Desktop::Kde, "Breeze", "smallestReadableFont")] {
            let home = std::env::temp_dir().join(format!("gnomac-prefs-{}-{}", desktop.id(), std::process::id()));
            let record = home.join(".local/state/gnomac/prefs");
            std::fs::create_dir_all(record.parent().unwrap()).unwrap();
            let mut c = Config { desktop, keyboard_match: false, dark: true, ..Config::default() };
            // a machine from 0.2.0 has no record: its settings stay, except what is switched right now
            let out = apply_in(&home, &c, "");
            assert!(!out.contains("SET") && out.contains("prefs applied"), "{out}");
            std::fs::remove_file(&record).unwrap();
            let out = apply_in(&home, &c, "dark");
            assert!(out.contains(dark) && !out.contains(text), "{out}");
            assert!(!apply_in(&home, &c, "").contains("SET"));
            // changed since: that one alone; the same value again only when the user asks for it
            c.large_text = true;
            let out = apply_in(&home, &c, "");
            assert!(out.contains(text) && !out.contains(dark), "{out}");
            assert!(!apply_in(&home, &c, "").contains("SET") && apply_in(&home, &c, "dark").contains(dark));
            // a new machine: setup leaves an empty record, everything is applied
            std::fs::write(&record, "").unwrap();
            let out = apply_in(&home, &c, "");
            assert!(out.contains(dark) && out.contains(text), "{out}");
            // no record, but switched in Gnomac while the machine was stopped: that one is applied, the rest stays
            std::fs::remove_file(&record).unwrap();
            c.switched = vec!["dark"];
            let out = apply_in(&home, &c, "");
            assert!(out.contains(dark) && !out.contains(text), "{out}");
            assert!(!apply_in(&home, &c, "").contains("SET"));
            std::fs::remove_dir_all(&home).unwrap();
        }
    }

    #[test]
    fn a_keyboard_layout_gnomac_does_not_know_changes_nothing() {
        for (desktop, set) in [(Desktop::Gnome, "input-sources"), (Desktop::Kde, "LayoutList")] {
            let home = std::env::temp_dir().join(format!("gnomac-keys-{}-{}", desktop.id(), std::process::id()));
            std::fs::create_dir_all(home.join(".local/state/gnomac")).unwrap();
            std::fs::write(home.join(".local/state/gnomac/prefs"), "").unwrap();
            let script = prefs_script(&Config { desktop, keyboard_match: false, ..Config::default() }, "");
            let set_by = |xkb: &str| run_prefs(&home, &script.replacen("P_XKB=''", &format!("P_XKB='{xkb}'"), 1), "default").contains(set);
            // ABC, Russian, ABC: the layouts set in Linux meanwhile stay; German is a change
            assert_eq!(["us+mac", "", "us+mac", "de+mac"].map(set_by), [true, false, false, true], "{desktop:?}");
            std::fs::remove_dir_all(&home).unwrap();
        }
    }

    #[test]
    fn plasma_s_panel_follows_the_colors_unless_the_user_picked_a_style() {
        let home = std::env::temp_dir().join(format!("gnomac-panel-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let script = prefs_script(&Config { desktop: Desktop::Kde, ..Config::default() }, "");
        // a machine from 0.2.0 has no record: nothing else is applied, this is
        assert!(run_prefs(&home, &script, "").contains("--file plasmarc --group Theme --key name default"));
        assert!(!run_prefs(&home, &script, "breeze-dark").contains("plasmarc"));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_settings_update_keeps_what_others_wrote() {
        let dir = std::env::temp_dir().join(format!("gnomac-settings-{}", std::process::id()));
        let path = dir.join("settings");
        let none = Overrides::default();
        // no folder yet
        assert!(Config::update_file(&path, &none, |c| c.dark = true).unwrap().dark);
        // which ones were switched is remembered, also when it is switched back
        let c = Config::update_file(&path, &none, |c| (c.dark, c.mic) = (false, true)).unwrap();
        assert_eq!((c.switched.as_slice(), &Config::read(&path)), (["dark"].as_slice(), &c));
        std::fs::write(&path, "machine=desk\ndark=1\n").unwrap();
        let c = Config::update_file(&path, &none, |c| c.mic = true).unwrap();
        assert_eq!((c.machine(), c.dark, c.mic), ("desk", true, true));
        assert_eq!(Config::read(&path), c);
        // an override is in force, not saved
        let env = Overrides { machine: Some("x".into()), desktop: None };
        assert_eq!(Config::update_file(&path, &env, |c| c.camera = true).unwrap().machine(), "x");
        assert_eq!(Config::read(&path), Config { camera: true, ..c });
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temporary file left");
        // it can't be written: an error, and the old file stays
        assert!(Config::update_file(&path.join("x"), &none, |_| {}).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_release_check_keeps_the_answer_and_tries_again_in_an_hour() {
        let now = 1_800_000_000;
        assert_eq!(parse_release_cache(&release_cache(now, Some("v9.0.0".into()), "")), (now, "v9.0.0".into()));
        let (at, tag) = parse_release_cache(&release_cache(now, None, "v9.0.0"));
        assert_eq!((now + RETRY - at, tag.as_str()), (DAY, "v9.0.0"));
        // never an answer, and a broken file: asked again, nothing offered
        for t in [release_cache(now, None, ""), "garbage".into(), String::new()] {
            assert!(!newer(&parse_release_cache(&t).1, "0.2.1"), "{t}");
        }
        assert_eq!(parse_release_cache("garbage").0, 0);
        assert_eq!(parse_tag(r#"{"id": 1, "tag_name": "v0.3.0", "name": "x"}"#).as_deref(), Some("v0.3.0"));
        assert_eq!(parse_tag(r#"{"message": "API rate limit exceeded"}"#), None);
    }

    #[test]
    fn update_leaves_gnome_alone_when_its_next_viewer_does_not_build() {
        let dir = std::env::temp_dir().join(format!("gnomac-mdk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let viewer = dir.join("mutter-devkit");
        let script = UPDATE_SCRIPT.replace("/opt/gnomac/mdk", dir.to_str().unwrap());
        for (builds, held) in [("true", false), ("false", true)] {
            std::fs::write(&viewer, "old").unwrap();
            std::fs::set_permissions(&viewer, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
            // the build leaves its result next to the viewer in use
            std::fs::write(
                dir.join("build.sh"),
                format!("{builds} || exit 1; cd {}; cp -p mutter-devkit mutter-devkit.next; echo \"$1\" > mutter-devkit.next.version", dir.display()),
            )
            .unwrap();
            let stub = "dnf() { case $* in *repoquery*) echo 51-2;; *) echo \"dnf $*\";; esac; }; flatpak() { :; }
                rpm() { echo 51-2; }; sudo() { shift; \"$@\"; }\n";
            let out = Command::new("bash").arg("-c").arg(format!("{stub}{script}")).output().unwrap();
            let text = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success(), "{text}{}", String::from_utf8_lossy(&out.stderr));
            assert_eq!((text.contains("GNOMAC_GNOME_HELD"), text.contains("--exclude=mutter*")), (held, held), "{text}");
            assert_eq!(dir.join("mutter-devkit.version").exists(), !held);
            let _ = std::fs::remove_file(dir.join("mutter-devkit.version"));
        }
        std::fs::remove_dir_all(&dir).unwrap();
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
