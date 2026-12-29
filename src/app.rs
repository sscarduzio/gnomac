//! What the GUI and the CLI both do: settings, status, and the machine/window operations.
use crate::bridge;
use crate::provision::{Desktop, Recorded};
use crate::vm::{self, Machine, Snapshot, Vm};
use crate::{chrome, first, provision};
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::time::Duration;

/// A machine's settings, which are in its machine.json, and the app's own (`Pref::app`).
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// which machine: its folder
    pub machine: String,
    /// what people call it
    pub name: String,
    pub desktop: Desktop,
    /// the optional apps setup installs (a set-up machine's own record says what it has)
    pub extras: Vec<String>,
    /// The desktop opens in macOS full screen
    pub immersive: bool,
    /// Linux keyboard layout follows the Mac's (keyboard.rs)
    pub keyboard_match: bool,
    pub dark: bool,
    pub large_text: bool,
    /// Open the machine used last when the app opens
    pub launch_on_open: bool,
    /// Linux programs may use the Mac's camera, its microphone. The engine sees to it
    pub camera: bool,
    pub mic: bool,
    /// In full screen the shortcuts macOS keeps for itself go to Linux. Needs the Accessibility permission
    pub cmd_capture: bool,
    /// Option is Linux's Super key, and Cmd its Alt
    pub option_super: bool,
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
            machine: Desktop::Kde.default_machine().into(),
            name: Desktop::Kde.short().into(),
            desktop: Desktop::Kde,
            extras: vec![],
            immersive: false,
            keyboard_match: true,
            dark: false,
            large_text: false,
            launch_on_open: false,
            camera: false,
            mic: false,
            cmd_capture: true,
            option_super: false,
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
    /// the app's, not a machine's
    pub app: bool,
}
const fn pref(key: &'static str, cli: &'static str, in_guest: bool, field: fn(&mut Config) -> &mut bool) -> Pref {
    Pref { key, cli, field, in_guest, app: false }
}
pub const PREFS: &[Pref] = &[
    pref("immersive", "immersive", false, |c| &mut c.immersive),
    pref("keyboard_match", "keyboard", true, |c| &mut c.keyboard_match),
    pref("dark", "dark", true, |c| &mut c.dark),
    pref("large_text", "large-text", true, |c| &mut c.large_text),
    Pref { app: true, ..pref("launch_on_open", "launch-on-open", false, |c| &mut c.launch_on_open) },
    pref("camera", "camera", false, |c| &mut c.camera),
    pref("mic", "mic", false, |c| &mut c.mic),
    pref("cmd_capture", "cmd-capture", false, |c| &mut c.cmd_capture),
    pref("option_super", "option-super", false, |c| &mut c.option_super),
    pref("passkey", "passkey", false, |c| &mut c.passkey),
    pref("clipboard", "clipboard", false, |c| &mut c.clipboard),
    Pref { app: true, ..pref("update_check", "update-check", false, |c| &mut c.update_check) },
];

/// Where the settings are: each machine's in its machine.json, the app's own in app.json. `settings`, where Gnomac 0.3 and older
/// kept one set for all machines, is only read: a machine without settings of its own has those until it gets some (`take_over`),
/// and so does the first new one.
struct Store {
    /// app.json and `settings`
    dir: PathBuf,
    vm: Vm,
    /// GNOMAC_DESKTOP and GNOMAC_MACHINE: this run's desktop and machine, never saved (tests)
    desktop: Option<Desktop>,
    machine: Option<String>,
}

impl Store {
    fn real() -> Store {
        let var = |k| std::env::var(k).ok();
        Store {
            dir: bridge::support_dir(),
            vm: vm::files(),
            desktop: var("GNOMAC_DESKTOP").and_then(|d| Desktop::parse(&d)),
            machine: var("GNOMAC_MACHINE").filter(|m| valid_machine_name(m)),
        }
    }
    fn app(&self) -> Value {
        vm::read_json(&self.dir.join("app.json")).ok().flatten().unwrap_or_else(|| json!({}))
    }
    /// The settings of Gnomac 0.3 and older, or the ones everything starts with. Its `machine` is the one selected there.
    fn old(&self) -> Config {
        Config::parse(&std::fs::read_to_string(self.dir.join("settings")).unwrap_or_default())
    }
    /// The machine that commands, links and the menu are about: this run's, else the one used last, else the first there is.
    fn current(&self, app: &Value, old: &Config) -> Option<String> {
        if self.machine.is_some() {
            return self.machine.clone();
        }
        let all = self.vm.machines().unwrap_or_default();
        let all = || all.iter().filter(|m| self.desktop.is_none_or(|d| d == m.desktop));
        let there = |name: &str| all().find(|m| m.name == name);
        let m = app["machine"].as_str().and_then(there).or_else(|| there(&old.machine)).or_else(|| all().max_by_key(|m| m.opened));
        m.map(|m| m.name.clone())
    }
    fn load(&self, machine: Option<&str>) -> Config {
        let (app, old) = (self.app(), self.old());
        let machine = machine.map(String::from).or_else(|| self.current(&app, &old));
        // this run's own, or one that isn't there yet
        let desktop = self.desktop.filter(|_| machine.is_none() || self.machine.is_none() || self.machine == machine);
        let mut c = old;
        for p in PREFS.iter().filter(|p| p.app) {
            *(p.field)(&mut c) = app[p.key].as_bool().unwrap_or(c.get(p.key));
        }
        let saved = machine.as_ref().and_then(|m| self.vm.saved(m).ok().flatten());
        c.desktop = desktop.unwrap_or(c.desktop);
        c.machine = machine.unwrap_or_else(|| c.desktop.default_machine().into());
        c.name = default_name(&c.machine, c.desktop);
        if let Some(v) = saved {
            c.take(&v);
            c.desktop = desktop.unwrap_or(c.desktop);
        }
        c
    }
    /// Change saved settings: read again right before writing (the app and `gnomac set` both write them). Returns the ones now in
    /// force.
    fn update(&self, machine: &str, change: impl FnOnce(&mut Config)) -> Result<Config, String> {
        static WRITING: Mutex<()> = Mutex::new(());
        let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let was = self.load(Some(machine));
        let mut c = was.clone();
        change(&mut c);
        let new = PREFS.iter().filter(|p| p.in_guest && c.get(p.key) != was.get(p.key) && !c.switched.contains(&p.key)).map(|p| p.key);
        let new: Vec<_> = new.collect();
        c.switched.extend(new);
        let changed = |app| PREFS.iter().any(|p| p.app == app && c.get(p.key) != was.get(p.key));
        if changed(true) {
            self.write_app(|v| PREFS.iter().filter(|p| p.app).for_each(|p| v[p.key] = c.get(p.key).into()))?;
        }
        if changed(false) || !changed(true) {
            self.vm.change(machine, |v| c.put(v))?;
        }
        Ok(c)
    }
    fn write_app(&self, change: impl FnOnce(&mut Value)) -> Result<(), String> {
        let _one = vm::writing();
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let mut v = self.app();
        change(&mut v);
        vm::write_json(&self.dir.join("app.json"), &v)
    }
    /// Commands, links and the menu are about this machine from now on.
    fn select(&self, machine: &str) -> Result<(), String> {
        if self.app()["machine"] == machine { Ok(()) } else { self.write_app(|v| v["machine"] = machine.into()) }
    }
    /// Note down a new machine, for `setup` to make. `machine`: its folder, if that matters. It starts with the settings of the machine
    /// used last, so what is dark stays dark; apps are chosen for each. The first one has all settings of Gnomac 0.3.
    fn create(&self, desktop: Desktop, name: &str, machine: Option<&str>) -> Result<Config, String> {
        let all = self.vm.machines()?;
        let name = check_name(&all, "", name)?;
        let mut c = match (all.is_empty(), self.app()["machine"].is_string()) {
            (false, _) => Config { extras: vec![], ..Store { machine: None, desktop: None, dir: self.dir.clone(), vm: self.vm.clone() }.load(None) },
            (_, true) => Config::default(), // those of 0.3 had their turn
            _ => self.old(),
        };
        let base = desktop.default_machine();
        let mut free = (1..).map(|i| if i == 1 { base.to_string() } else { format!("{base}-{i}") }).filter(|m| self.vm.free(m));
        (c.machine, c.desktop, c.name) = (machine.map(String::from).or_else(|| free.next()).unwrap_or_default(), desktop, name);
        c.switched.clear(); // a new machine gets them all anyway
        if !desktop.on_fedora() {
            c.extras.clear(); // it has an installer of its own
        }
        let mut v = json!({"desktop": desktop.id(), "name": c.name});
        c.put(&mut v);
        self.vm.ask_for(&c.machine, &v)?;
        self.select(&c.machine)?;
        Ok(c)
    }
    fn take_over(&self) {
        for m in self.vm.machines().unwrap_or_default() {
            if self.vm.saved(&m.name).is_ok_and(|v| v.is_some_and(|v| v["settings"].is_null())) {
                let c = self.load(Some(&m.name));
                if let Err(e) = self.vm.change(&m.name, |v| c.put(v)) {
                    log(&format!("the settings of '{}': {e}", m.name));
                }
            }
        }
    }
}

/// What a machine without a name of its own is called.
fn default_name(machine: &str, d: Desktop) -> String {
    if machine == d.default_machine() { d.short().into() } else { machine.into() }
}

/// The name to offer for a new machine: "KDE", then "KDE 2".
pub fn new_name(all: &[Machine], d: Desktop) -> String {
    let names = (1..).map(|i| if i == 1 { d.short().to_string() } else { format!("{} {i}", d.short()) });
    names.into_iter().find(|n| check_name(all, "", n).is_ok()).unwrap()
}

const NAME_MAX: usize = 40;

/// `name` as it is saved, or why `machine` can't be called that.
pub fn check_name(all: &[Machine], machine: &str, name: &str) -> Result<String, String> {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).collect();
    if name.is_empty() {
        return Err("Please type a name.".into());
    }
    if name.chars().count() > NAME_MAX {
        return Err(format!("This name is too long: {NAME_MAX} characters at most."));
    }
    // nor what another one's folder is called: commands take both
    let is = |other: &str| other.to_lowercase() == name.to_lowercase();
    match all.iter().find(|m| m.name != machine && (is(&m.called) || is(&m.name))) {
        Some(m) => Err(format!("There is a machine called \"{}\" already.", if is(&m.called) { &m.called } else { &m.name })),
        None => Ok(name),
    }
}

/// Call a machine something else. Its folder and everything in Linux stay as they are.
pub fn rename(machine: &str, name: &str) -> Result<(), String> {
    let vm = vm::files();
    let name = check_name(&vm.machines()?, machine, name)?;
    vm.change(machine, |v| v["name"] = name.into())
}

impl Config {
    /// The file of Gnomac 0.3 and older. ("machine" is the selected desktop's: all that 0.2.0 wrote)
    pub fn parse(text: &str) -> Config {
        // 0.2.0 wrote no desktop: there was only GNOME
        let mut c = Config { desktop: if text.is_empty() { Desktop::Kde } else { Desktop::Gnome }, ..Config::default() };
        let (mut current, mut of_desktop) = (None, vec![]);
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let (k, v) = (k.trim(), v.trim());
            if let Some(p) = PREFS.iter().find(|p| p.key == k) {
                *(p.field)(&mut c) = v == "1" || v == "true";
            }
            match k {
                "machine" => current = Some(v),
                "desktop" => c.desktop = Desktop::parse(v).unwrap_or(Desktop::Gnome),
                "extras" => c.extras = known_extras(v.split(',')),
                "switched" => c.switched = known_prefs(v.split(',')),
                _ => of_desktop.extend(k.strip_prefix("machine.").and_then(Desktop::parse).map(|d| (d, v))),
            }
        }
        let named = current.or(of_desktop.iter().find(|m| m.0 == c.desktop).map(|m| m.1)).filter(|m| valid_machine_name(m));
        c.machine = named.unwrap_or(c.desktop.default_machine()).into();
        c
    }
    /// From what is saved about a machine.
    fn take(&mut self, v: &Value) {
        self.desktop = v["desktop"].as_str().and_then(Desktop::parse).unwrap_or_default();
        self.name = v["name"].as_str().map_or_else(|| default_name(&self.machine, self.desktop), String::from);
        let s = &v["settings"];
        if s.is_null() {
            return; // from before machines had their own
        }
        let words = |k: &str| s[k].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>();
        (self.extras, self.switched) = (known_extras(words("extras").into_iter()), known_prefs(words("switched").into_iter()));
        let start = Config::default();
        for p in PREFS.iter().filter(|p| !p.app) {
            *(p.field)(self) = s[p.key].as_bool().unwrap_or(start.get(p.key));
        }
    }
    fn put(&self, v: &mut Value) {
        let mut s = v["settings"].take();
        if !s.is_object() {
            s = json!({});
        }
        PREFS.iter().filter(|p| !p.app).for_each(|p| s[p.key] = self.get(p.key).into());
        (s["extras"], s["switched"]) = (json!(self.extras), json!(self.switched));
        v["settings"] = s;
    }
    /// The settings of a machine whose machine.json is at hand (vm.rs).
    pub fn saved_in(machine: &str, v: &Value) -> Config {
        let mut c = if v["settings"].is_null() { Store::real().old() } else { Config::default() };
        c.machine = machine.into();
        c.take(v);
        c
    }
    pub fn get(&self, key: &str) -> bool {
        PREFS.iter().find(|p| p.key == key).is_some_and(|p| *(p.field)(&mut self.clone()))
    }
    /// The current machine's (`Store::current`); it may not be there yet.
    pub fn load() -> Config {
        Store::real().load(None)
    }
    pub fn of(machine: &str) -> Config {
        Store::real().load(Some(machine))
    }
    /// By name or folder, for `--machine`. None: there is no such machine.
    pub fn find(name: &str) -> Result<Option<Config>, String> {
        let all = vm::files().machines()?;
        let is = |other: &str| other.to_lowercase() == name.trim().to_lowercase();
        Ok(all.iter().find(|m| is(&m.called) || is(&m.name)).map(|m| Config::of(&m.name)))
    }
    pub fn update(machine: &str, change: impl FnOnce(&mut Config)) -> Result<Config, String> {
        Store::real().update(machine, change)
    }
    pub fn create(desktop: Desktop, name: &str, machine: Option<&str>) -> Result<Config, String> {
        Store::real().create(desktop, name, machine)
    }
    /// Want an optional app or not, with what must come or go with it.
    pub fn choose_extra(&mut self, id: &str, install: bool) {
        provision::choose(&mut self.extras, id, install);
    }
}

fn known_extras<'a>(ids: impl Iterator<Item = &'a str>) -> Vec<String> {
    ids.map(str::trim).filter(|e| provision::EXTRAS.iter().any(|(id, _)| id == e)).map(String::from).collect()
}

fn known_prefs<'a>(keys: impl Iterator<Item = &'a str>) -> Vec<&'static str> {
    let keys: Vec<_> = keys.map(str::trim).collect();
    PREFS.iter().map(|p| p.key).filter(|k| keys.contains(k)).collect()
}

pub fn select(machine: &str) {
    if let Err(e) = Store::real().select(machine) {
        log(&e);
    }
}

/// Give the machines from before each had settings of its own what applied to all of them until now.
pub fn take_over() {
    Store::real().take_over();
}

/// Gnomac 0.3 or older was used on this Mac: its machines are still in OrbStack.
pub fn had_orbstack() -> bool {
    bridge::support_dir().join("settings").exists()
}

/// The script that applies the preferences that changed since the last time (guest/pref.sh), `now` in any case.
fn prefs_script(cfg: &Config, now: &str) -> String {
    let b = |x: bool| if x { "1" } else { "0" };
    let keys = if cfg.keyboard_match { crate::keyboard::current().unwrap_or_default().1 } else { String::new() };
    format!(
        "P_DARK={} P_KEYS={} P_LARGE_TEXT={} P_NOW={now} P_SWITCHED={}\n{}\n{}",
        b(cfg.dark),
        provision::shq(&keys),
        b(cfg.large_text),
        provision::shq(&cfg.switched.join(" ")),
        provision::asset("pref.sh"),
        provision::asset(cfg.desktop.prefs())
    )
}

/// Push the preferences into the running machine, live while the desktop runs. `now`: the one just switched, or "".
pub fn apply_prefs(o: &Vm, cfg: &Config, now: &str) -> Result<(), String> {
    o.peek(&cfg.machine, &prefs_script(cfg, now), vm::SLOW).map(drop)
}

/// Another keyboard layout was chosen on the Mac: Linux follows. The process that watches this machine calls it.
pub extern "C" fn layout_changed() {
    let c = Config::of(&std::env::args().nth(2).unwrap_or_default());
    if c.keyboard_match {
        let done = (0..10).any(|_| {
            vm::require().and_then(|o| apply_prefs(&o, &c, "")).is_ok() || {
                std::thread::sleep(Duration::from_secs(3)); // Linux is starting
                false
            }
        });
        log(&format!("the Mac's keyboard layout changed{}", if done { "" } else { ", and Linux didn't take it" }));
    }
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
    /// the part of Gnomac that runs Linux, or why it can't
    pub vm: Option<Result<Vm, String>>,
    /// None: it doesn't exist, or (with `error`) unknown
    pub machine: Option<Machine>,
    /// What setup recorded in the machine. None: not running, or unknown.
    pub setup: Option<Recorded>,
    pub snapshots: Option<Vec<Snapshot>>,
    pub resources: Option<vm::Resources>,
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
}

/// Gather everything shown in the window. Never starts a stopped machine. `probe`: also look inside a running machine
/// (setup steps, the desktop's version); off while an action runs.
pub fn status(cfg: &Config, probe: bool) -> Status {
    let m = &cfg.machine;
    let mut s = Status { vm: Some(vm::require()), locked: setup_running(m), ..Default::default() };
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
    o.start_in(&cfg.machine, cfg.immersive)
}

/// The machine whose window the user looks at.
pub fn in_front(o: &Vm, all: &[Machine]) -> Option<String> {
    let front = NSWorkspace::sharedWorkspace().frontmostApplication()?.processIdentifier();
    all.iter().find(|m| m.running() && o.pid(&m.name) == Some(front)).map(|m| m.name.clone())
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

/// The current machine, for `gnomac setup`: noted down now if there is none, or none with this desktop.
pub fn machine_for(desktop: Option<Desktop>) -> Result<Config, String> {
    let mut store = Store::real();
    store.desktop = desktop.or(store.desktop);
    let c = store.load(None);
    if store.vm.saved(&c.machine)?.is_some() {
        return Ok(c);
    }
    let name = new_name(&store.vm.machines()?, c.desktop);
    store.create(c.desktop, if store.machine.is_some() { &c.name } else { &name }, Some(&c.machine))
}

/// Create the machine if needed, then provision it. `on` gets progress events. `cancel` set: a new machine's download and unpacking
/// stop, and nothing of it stays, not even its name.
pub fn setup(o: &Vm, cfg: &Config, cancel: &AtomicBool, on: &mut dyn FnMut(provision::Event)) -> Result<provision::Done, String> {
    let _held = lock_setup(&cfg.machine)?;
    setup_locked(o, cfg, cancel, on)
}

fn setup_locked(o: &Vm, cfg: &Config, cancel: &AtomicBool, on: &mut dyn FnMut(provision::Event)) -> Result<provision::Done, String> {
    let machine = &cfg.machine;
    match o.machine(machine)? {
        None => {
            let made = first::new_machine(o, machine, cfg.desktop, cancel, &mut |l| on(provision::Event::Making(l)));
            if cancel.load(SeqCst) && o.machine(machine)?.is_none() {
                first::forget(o, machine)?;
            }
            made?;
        }
        Some(m) => {
            first::refuse(&m, cfg.desktop)?;
            o.start(machine)?;
        }
    }
    let cfg = &Config { desktop: cfg.desktop, ..Config::of(machine) }; // the apps and settings chosen during the download count too
    let done = provision::run(o, machine, cfg.desktop, &shared_dir().to_string_lossy(), &cfg.extras, on)?;
    apply_prefs(o, cfg, "")?;
    // a new machine started without a desktop
    o.exec(machine, true, &["systemctl", "start", DESKTOP_UNIT], b"", vm::SLOW)?;
    if o.saved(machine)?.is_some_and(|v| v["unfinished"] == true) {
        o.change(machine, |v| v["unfinished"] = false.into())?;
    }
    Ok(done)
}

/// Linux's service that is the desktop; the engine starts it with Linux.
const DESKTOP_UNIT: &str = "desk";

/// Remove optional apps, then install others: how each went. For a machine not set up yet it is a choice, followed at setup:
/// no outcomes then.
pub fn set_extras(
    o: &Vm,
    cfg: &Config,
    remove: &[&str],
    install: &[&str],
    on: &mut dyn FnMut(provision::Event),
) -> Result<(Vec<provision::Outcome>, Vec<provision::Outcome>), String> {
    let m = &cfg.machine;
    if let Some(there) = o.machine(m)? {
        let _held = lock_setup(m)?;
        if !there.running() {
            boot(o, cfg)?;
        }
        if provision::recorded(o, m, cfg.desktop, &[], vm::SLOW)?.installed {
            let mut change = |ids: &[&str], install| match ids {
                [] => Ok(vec![]),
                _ => provision::set_extras(o, m, cfg.desktop, &shared_dir().to_string_lossy(), ids, install, on),
            };
            return Ok((change(remove, false)?, change(install, true)?));
        }
    }
    Config::update(m, |c| {
        remove.iter().for_each(|id| c.choose_extra(id, false));
        install.iter().for_each(|id| c.choose_extra(id, true));
    })
    .map(|_| Default::default())
}

/// A switch the engine keeps (camera, microphone, keys): remembered, and at once if Linux runs.
pub fn set_live(o: &Vm, machine: &str, key: &'static str, on: bool) -> Result<(), String> {
    let field = PREFS.iter().find(|p| p.key == key).ok_or("no such setting")?.field;
    let mut was = false;
    Config::update(machine, |c| was = std::mem::replace(field(c), on))?;
    if !o.running(machine)? {
        return Ok(());
    }
    if let Err(e) = o.tell(machine, &format!("{key} {}", u8::from(on))) {
        Config::update(machine, |c| *field(c) = was)?; // never says off while it is on
        return Err(e);
    }
    if key == "camera" && on {
        o.peek(machine, "sudo -n systemctl restart mac-camera", vm::SLOW)?; // plugs it in
    }
    Ok(())
}

/// Turn phone passkeys on or off and remember it. The app's poller connects (`reconcile_passkeys`).
/// A stopped machine is left stopped: the setting is saved and its unit follows at the next open_window.
pub fn set_passkey(o: &Vm, machine: &str, on: bool) -> Result<(), String> {
    if o.running(machine)? {
        bridge::guest(o, machine, on)?;
    }
    Config::update(machine, |c| c.passkey = on).map(drop)
}

/// Passkeys as the saved setting says, for each machine while it runs. Called by the app's poller.
/// `busy`: an action runs (it may be stopping the machine): nothing new is started.
pub fn reconcile_passkeys(cfg: &Config, machine_running: bool, busy: bool) {
    let want = cfg.passkey && machine_running;
    if !want || !busy {
        bridge::connect(&cfg.machine, want);
    }
}

pub fn stop_machine(o: &Vm, machine: &str) -> Result<(), String> {
    bridge::connect(machine, false);
    o.stop(machine).inspect_err(|_| {
        show_window(o, machine); // with the question
    })
}

/// Start Linux if it is off, bring what was changed meanwhile in line, and show its window.
pub fn open_window(o: &Vm, cfg: &Config) -> Result<(), String> {
    let machine = &cfg.machine;
    select(machine);
    show_soon(o, machine);
    boot(o, cfg)?;
    provision::refuse_other_desktop(o, machine, cfg.desktop)?;
    // The preferences changed since they were last applied (the machine was off, or the other desktop selected) and passkeys: an
    // older Gnomac's machine, its upgrade put off, may not have those, and opens all the same.
    // The desktop runs already, unless someone stopped it
    let script = format!(
        "userbus\n(set +e; trap - ERR\n{}\n)\n{}\nsudo -n systemctl start {DESKTOP_UNIT}",
        prefs_script(cfg, ""),
        if cfg.passkey {
            // on since Linux was last asked: a Chrome that runs already doesn't know
            chrome::guest("systemctl --user is-active -q mac-passkey || { systemctl --user enable --now mac-passkey && chrome_anew; } || true")
        } else {
            "systemctl --user disable --now mac-passkey || true".into()
        }
    );
    o.script_within(machine, &provision::step_script(&script, &shared_dir().to_string_lossy()), Some(vm::SLOW), &mut |_| {}).map(drop)
}

// rpm -q fails when one of the packages isn't installed: each desktop has only its own
const UPDATE_SCRIPT: &str = r#"set -euo pipefail
pk() { { rpm -q gnome-shell mutter kwin plasma-workspace mesa-dri-drivers mesa-vulkan-drivers 2>/dev/null || true; } | sort; }
# no update of GNOME Software's own at the next start, on top of this one
sudo -n dnf5 offline clean >/dev/null 2>&1 || true
B=$(pk)
sudo -n dnf upgrade --refresh -y
flatpak update -y --noninteractive || echo GNOMAC_FLATPAK_FAILED
[ "$B" = "$(pk)" ] || echo GNOMAC_SHELL_CHANGED
"#;

/// Omarchy's own: packages, its migrations. Nobody is there to answer questions.
const OMARCHY_UPDATE: &str = r#"set -euo pipefail
pk() { pacman -Q hyprland aquamarine quickshell omarchy mesa vulkan-virtio 2>/dev/null || true; }
B=$(pk)
bash -lc 'omarchy-update -y' </dev/null
[ "$B" = "$(pk)" ] || echo GNOMAC_SHELL_CHANGED
"#;

/// Update Fedora and Flatpak apps in the machine (same release: dnf upgrade never moves to the next Fedora), after a
/// `pre-update-*` snapshot, for which Linux shuts down, then rerun setup so Flatpak's GPU driver follows. Once that worked, only
/// the last 2 of those snapshots are kept. Returns what the user should know.
pub fn update(o: &Vm, cfg: &Config, on: &mut dyn FnMut(provision::Event)) -> Result<String, String> {
    let machine = &cfg.machine;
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
    let out = o.script(machine, if cfg.desktop.on_fedora() { UPDATE_SCRIPT } else { OMARCHY_UPDATE }, &mut |l| on(provision::Event::Line(l))).map_err(hint)?;
    let done = setup_locked(o, cfg, &AtomicBool::new(false), on).map_err(hint)?;
    for n in old_updates(o.snapshots(machine).unwrap_or_default().into_iter().map(|s| s.name).collect()) {
        if let Err(e) = o.delete_snapshot(machine, &n) {
            on(provision::Event::Line(&format!("snapshot {n} not deleted: {e}")));
        }
    }
    let mut note = vec!["Updated.".to_string()];
    if out.contains("GNOMAC_FLATPAK_FAILED") {
        note.push("Some Flatpak apps could not be updated (details in the log).".into());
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
    if !o.running(&cfg.machine)? {
        return Err("The desktop is not open".into());
    }
    show_window(o, &cfg.machine);
    o.tell(&cfg.machine, "full")
}

/// Put a snapshot back; Linux is off afterwards. Returns the name of the snapshot that keeps what was replaced.
pub fn restore(o: &Vm, machine: &str, snapshot: &str) -> Result<String, String> {
    stop_machine(o, machine)?;
    o.restore(machine, snapshot)
}

/// Delete a machine, or forget one that setup hasn't made.
pub fn delete(o: &Vm, machine: &str) -> Result<(), String> {
    let held = lock_setup(machine)?;
    if o.machine(machine).is_ok_and(|m| m.is_none()) {
        first::forget(o, machine)?;
    } else {
        stop_machine(o, machine)?;
        o.delete(machine)?;
    }
    drop(held);
    let _ = std::fs::remove_file(lock_file(machine));
    Ok(())
}

/// A snapshot of the disk needs Linux off: it shuts down for it and comes back.
pub fn snapshot(o: &Vm, cfg: &Config, name: Option<&str>) -> Result<String, String> {
    let was = o.running(&cfg.machine)?;
    stop_machine(o, &cfg.machine)?;
    let name = o.snapshot(&cfg.machine, name);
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
    use std::path::Path;

    /// A folder of its own for the settings, and machines (fake_vm's "m", and more)
    fn store(name: &str) -> Store {
        let vm = vm::fake_vm(&format!("store-{name}"), "stopped", "");
        let s = Store { dir: vm.root.join("support"), vm, desktop: None, machine: None };
        std::fs::remove_dir_all(s.vm.root.join("m")).unwrap();
        std::fs::create_dir(&s.dir).unwrap();
        s
    }
    /// A machine as Gnomac's own engine had it before each got its settings
    fn plain(s: &Store, name: &str, desktop: &str) {
        std::fs::create_dir(s.vm.root.join(name)).unwrap();
        std::fs::write(s.vm.root.join(name).join("machine.json"), format!(r#"{{"desktop":"{desktop}","distro":"fedora","user":"t","cpus":4}}"#)).unwrap();
    }
    fn gone(s: Store) {
        std::fs::remove_dir_all(&s.vm.root).unwrap();
    }

    /// As 0.3.2 left it, on a Mac with both desktops and machine names of the user's own
    const OF_032: &str = "desktop=kde\nmachine=gnomac-kde\nmachine.gnome=gnomac\nmachine.kde=gnomac-kde\nextras=chrome,t3code\nswitched=dark\nimmersive=1\nkeyboard_match=1\ncmd_capture=1\ndark=1\nlarge_text=0\nautostart=1\nlaunch_on_open=1\ncamera=1\nmic=1\npasskey=1\nclipboard=0\nupdate_check=0\n";

    #[test]
    fn old_settings_files() {
        let c = Config::parse(OF_032);
        assert_eq!((c.desktop, c.machine.as_str(), c.extras.as_slice()), (Desktop::Kde, "gnomac-kde", ["chrome".to_string(), "t3code".into()].as_slice()));
        assert!(c.immersive && c.dark && c.camera && c.mic && c.passkey && c.launch_on_open && !c.clipboard && !c.update_check && !c.large_text);
        assert_eq!((c.switched.as_slice(), Config::parse("").machine.as_str()), (["dark"].as_slice(), "gnomac-kde"));
        assert_eq!(Config::parse("machine=plasma-1\ndesktop=kde\n").machine, "plasma-1", "0.2.0");
        assert_eq!(Config::parse("machine=rm -rf /\nextras=chrome, bogus ,t3code").extras.len(), 2);
        assert_eq!(Config::parse("machine=rm -rf /").machine, "gnome");
    }

    #[test]
    fn who_comes_from_0_3_keeps_the_settings() {
        let s = store("from03");
        std::fs::write(s.dir.join("settings"), OF_032).unwrap();
        let old = Config::parse(OF_032);
        // its machines are OrbStack's: here there is none yet, and looking changes nothing
        let c = s.load(None);
        assert_eq!((c.desktop, c.dark, c.launch_on_open, c.update_check), (Desktop::Kde, true, true, false));
        assert!(!s.dir.join("app.json").exists());
        // the first new one has it all, its apps too
        let kde = s.create(Desktop::Kde, " My  Linux ", None).unwrap();
        assert_eq!(kde, Config { machine: "gnomac-kde".into(), name: "My Linux".into(), switched: vec![], ..old.clone() });
        assert_eq!(s.load(None), kde);
        // the next one is like it, but for the apps
        s.update("gnomac-kde", |c| (c.large_text, c.immersive) = (true, false)).unwrap();
        let gnome = s.create(Desktop::Gnome, "GNOME", None).unwrap();
        assert!(
            gnome.dark && gnome.large_text && !gnome.immersive && !gnome.clipboard && gnome.camera && gnome.mic && gnome.passkey && gnome.extras.is_empty()
        );
        assert!(s.load(Some("gnomac-kde")).camera);
        // what the app itself has is still there, also once it is written anew; the old file is as it was, for 0.3.2
        s.update("gnome", |c| c.update_check = true).unwrap();
        let c = s.load(Some("gnomac-kde"));
        assert!(c.launch_on_open && c.update_check && c.large_text);
        assert_eq!(std::fs::read_to_string(s.dir.join("settings")).unwrap(), OF_032);
        // all deleted: the old values had their turn
        ["gnome", "gnomac-kde"].iter().for_each(|m| s.vm.forget(m).unwrap());
        assert!(!s.create(Desktop::Kde, "KDE", None).unwrap().camera);
        gone(s);
    }

    #[test]
    fn machines_that_shared_their_settings_get_their_own() {
        let s = store("shared");
        std::fs::write(s.dir.join("settings"), OF_032).unwrap();
        [("gnomac", "gnome"), ("gnomac-kde", "kde"), ("old", "gnome")].iter().for_each(|(m, d)| plain(&s, m, d));
        assert_eq!((s.load(None).machine.as_str(), s.load(None).name.as_str(), s.load(Some("gnomac")).name.as_str()), ("gnomac-kde", "KDE", "gnomac"));
        assert!(["gnomac", "gnomac-kde", "old"].iter().all(|m| s.load(Some(m)).dark && s.load(Some(m)).camera));
        s.take_over();
        std::fs::remove_file(s.dir.join("settings")).unwrap(); // not needed any more
        assert!(["gnomac", "gnomac-kde", "old"].iter().all(|m| s.load(Some(m)).dark && s.load(Some(m)).camera));
        // each has its own from now on
        s.update("old", |c| (c.dark, c.camera) = (false, false)).unwrap();
        assert!(!s.load(Some("old")).dark && s.load(Some("gnomac")).dark && s.load(Some("gnomac")).camera);
        let v = s.vm.saved("old").unwrap().unwrap();
        assert_eq!((&v["cpus"], &v["user"], &v["settings"]["dark"]), (&json!(4), &json!("t"), &json!(false)), "the rest stays");
        let before = s.vm.saved("old").unwrap();
        s.take_over();
        assert_eq!(s.vm.saved("old").unwrap(), before, "once");
        gone(s);
    }

    #[test]
    fn which_machine_a_command_is_about() {
        let mut s = store("current");
        let about = |s: &Store| {
            let c = s.load(None);
            (c.machine, c.desktop)
        };
        assert_eq!(about(&s), ("gnomac-kde".into(), Desktop::Kde), "none yet");
        s.create(Desktop::Kde, "KDE", None).unwrap();
        s.create(Desktop::Kde, "KDE 2", None).unwrap();
        s.create(Desktop::Gnome, "Work", None).unwrap();
        assert_eq!(about(&s), ("gnome".into(), Desktop::Gnome));
        s.select("gnomac-kde-2").unwrap();
        assert_eq!(about(&s), ("gnomac-kde-2".into(), Desktop::Kde));
        // --desktop: the one of that desktop, or a new one; not saved
        s.desktop = Some(Desktop::Gnome);
        assert_eq!(about(&s), ("gnome".into(), Desktop::Gnome));
        s.desktop = Some(Desktop::Omarchy);
        assert_eq!(about(&s), ("gnomac-omarchy".into(), Desktop::Omarchy));
        // GNOMAC_MACHINE: there or not, whatever desktop is asked for
        s.machine = Some("gnomac-kde".into());
        s.desktop = Some(Desktop::Gnome);
        assert_eq!(about(&s), ("gnomac-kde".into(), Desktop::Gnome), "setup refuses it then");
        assert_eq!(s.load(Some("gnomac-kde-2")).desktop, Desktop::Kde, "another one isn't meant");
        s.update("gnomac-kde", |c| c.dark = true).unwrap();
        s.machine = Some("x".into());
        assert_eq!(about(&s), ("x".into(), Desktop::Gnome));
        (s.machine, s.desktop) = (None, None);
        assert_eq!(
            (about(&s), s.load(Some("gnomac-kde")).desktop, s.load(Some("gnomac-kde")).dark),
            (("gnomac-kde-2".into(), Desktop::Kde), Desktop::Kde, true)
        );
        // it is gone: another one
        s.vm.forget("gnomac-kde-2").unwrap();
        assert!(s.vm.saved(&about(&s).0).unwrap().is_some());
        gone(s);
    }

    #[test]
    fn names() {
        let s = store("names");
        s.create(Desktop::Kde, "KDE", None).unwrap();
        let all = s.vm.machines().unwrap();
        assert_eq!((new_name(&all, Desktop::Kde), new_name(&all, Desktop::Gnome)), ("KDE 2".into(), "GNOME".into()));
        assert_eq!(check_name(&all, "", " Für\tdie  Arbeit 🐧\n"), Ok("Für die Arbeit 🐧".into()));
        for bad in ["", " \n ", "kde", " KDE ", "gnomac-kde", &"x".repeat(41)] {
            assert!(check_name(&all, "", bad).is_err() && s.create(Desktop::Kde, bad, None).is_err(), "{bad}");
        }
        assert_eq!(check_name(&all, "gnomac-kde", "kde"), Ok("kde".into()), "its own");
        assert!(s.create(Desktop::Kde, "Other", Some("../x")).is_err() && s.create(Desktop::Kde, "Other", Some("gnomac-kde")).is_err());
        gone(s);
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
            gsettings() { echo \"SET $*\"; }; kwriteconfig6() { echo \"SET $*\"; }
            plasma-apply-colorscheme() { echo \"SET $*\" >&2; }; XDG_RUNTIME_DIR=/x; systemctl() { false; }; sudo() { [ $2 != tee ] || cat >/dev/null; }; python3() { :; }\n";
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
    fn no_keyboard_layout_changes_nothing() {
        for (desktop, set) in [(Desktop::Gnome, "input-sources"), (Desktop::Kde, "LayoutList")] {
            let home = std::env::temp_dir().join(format!("gnomac-keys-{}-{}", desktop.id(), std::process::id()));
            std::fs::create_dir_all(home.join(".local/state/gnomac")).unwrap();
            std::fs::write(home.join(".local/state/gnomac/prefs"), "").unwrap();
            let script = prefs_script(&Config { desktop, keyboard_match: false, ..Config::default() }, "");
            let set_by = |keys: &str| run_prefs(&home, &script.replacen("P_KEYS=''", &format!("P_KEYS='{keys}'"), 1), "default").contains(set);
            // ABC, none, ABC: the layouts set in Linux meanwhile stay; German is a change
            assert_eq!(["ABC", "", "ABC", "German"].map(set_by), [true, false, false, true], "{desktop:?}");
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
        let s = store("update");
        plain(&s, "m", "gnome");
        assert!(s.update("m", |c| c.dark = true).unwrap().dark);
        // which ones were switched is remembered, also when it is switched back
        let c = s.update("m", |c| (c.dark, c.passkey) = (false, true)).unwrap();
        assert_eq!((c.switched.as_slice(), &s.load(Some("m"))), (["dark"].as_slice(), &c));
        s.vm.change("m", |v| (v["settings"]["dark"], v["settings"]["later"], v["name"]) = (true.into(), 7.into(), "Desk".into())).unwrap();
        let c = s.update("m", |c| c.immersive = true).unwrap();
        assert_eq!((c.name.as_str(), c.dark, c.passkey, c.immersive), ("Desk", true, true, true));
        assert_eq!((s.load(Some("m")), &s.vm.saved("m").unwrap().unwrap()["settings"]["later"]), (c, &json!(7)), "a newer Gnomac's stays too");
        assert!(s.update("none", |c| c.dark = true).is_err(), "there is no such machine, and none is made");
        assert!(s.update("none", |c| c.launch_on_open = true).unwrap().launch_on_open, "the app's own needs none");
        assert_eq!(std::fs::read_dir(&s.dir).unwrap().count(), 1, "no temporary file left");
        // it can't be read: an error, and nothing is written over it
        std::fs::write(s.vm.root.join("m/machine.json"), "{").unwrap();
        assert!(s.update("m", |c| c.dark = false).is_err() && std::fs::read_to_string(s.vm.root.join("m/machine.json")).unwrap() == "{");
        gone(s);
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
    fn machine_names() {
        assert!(valid_machine_name("gnome") && valid_machine_name("gnomac-e2e-1"));
        assert!(!valid_machine_name("") && !valid_machine_name("-x") && !valid_machine_name("A") && !valid_machine_name("a b") && !valid_machine_name("a;b"));
    }
}
