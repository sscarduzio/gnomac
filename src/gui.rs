//! The app window (sidebar + pages of cards, in the style of macOS settings apps) and the menu-bar item.
//! objc2 + AppKit, no UI toolkit. Work runs on background threads that write into `SHARED`; a 0.5 s timer on
//! the main thread redraws from it, and a poller refreshes the status every 3 s.
use crate::app::{self, Config, Status};
use crate::bridge::Kind;
use crate::keys;
use crate::orb::{self, Detect, Resources};
use crate::provision::{self, EXTRAS};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::RefCell;
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::Duration;

// ---------- shared state between worker threads and the UI ----------

struct Shared {
    /// a newer Gnomac release (from the daily check)
    update: Option<String>,
    status: Option<Status>,
    busy: Option<String>,
    progress: Option<f64>,
    message: String,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared { update: None, status: None, busy: None, progress: None, message: String::new() });
static REFRESH: AtomicBool = AtomicBool::new(true);
/// Gnomac's window is on screen (set by the UI tick): the poller refreshes every 3 s then, else every 30 s.
static VISIBLE: AtomicBool = AtomicBool::new(true);
/// Asked this run whether to bring an older machine's setup up to date (once per launch; Repair stays available).
static UPGRADE_ASKED: AtomicBool = AtomicBool::new(false);
/// Set once Full Disk Access shows up after the guided flow: the tick reopens that import.
static ACCESS_READY: AtomicIsize = AtomicIsize::new(0); // the import (act tag) to reopen

fn shared<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    f(&mut SHARED.lock().unwrap_or_else(|e| e.into_inner()))
}

fn cfg() -> Config {
    Config::load() // always from disk: `gnomac set` in a terminal changes it too
}

fn log(line: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(app::log_path()) {
        let _ = writeln!(f, "{line}");
    }
}

/// Run `f` on a worker thread, showing `what` meanwhile; one operation at a time.
fn work(what: &str, f: impl FnOnce() -> Result<String, String> + Send + 'static) {
    let started = shared(|s| {
        if let Some(b) = &s.busy {
            s.message = format!("Still busy: {b}. Try again when it finishes."); // the click is dropped, say why
            return false;
        }
        s.busy = Some(what.to_string());
        s.message = format!("{what}…");
        true
    });
    if !started {
        return;
    }
    log(&format!("== {what}"));
    std::thread::spawn(move || {
        // a panic must not leave the app busy forever
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err("internal error (details in the log)".into()));
        log(&format!("== result: {r:?}"));
        shared(|s| {
            s.busy = None;
            s.progress = None;
            s.message = r.unwrap_or_else(|e| format!("⚠️ {e}"));
        });
        REFRESH.store(true, Ordering::SeqCst);
    });
}

fn poller() {
    std::thread::spawn(|| {
        let mut ticks = 0;
        loop {
            // 3 s while someone looks or something is changing, 30 s otherwise: each poll runs several orbctl
            // processes (and a shell in the machine).
            let (busy, prev) = shared(|s| (s.busy.is_some(), s.status.clone()));
            let moving = prev.as_ref().and_then(|p| p.machine.as_ref()).is_some_and(|m| m.state != "running" && m.state != "stopped");
            let every = if VISIBLE.load(Ordering::SeqCst) || busy || moving { 12 } else { 120 };
            if REFRESH.swap(false, Ordering::SeqCst) || ticks >= every {
                let update = if cfg().update_check { app::available_update() } else { None }; // cached: one request a day
                shared(|s| s.update = update);
                let mut st = app::status(&cfg(), !busy);
                if busy && let Some(p) = prev {
                    (st.setup, st.gnome_version, st.viewer_stale, st.setup_by) = (p.setup, p.gnome_version, p.viewer_stale, p.setup_by); // not probed while an action runs
                }
                app::reconcile_bridges(st.running()); // the saved setting (GUI or CLI) decides what is captured
                (st.camera, st.mic) = (crate::bridge::running(Kind::Camera), crate::bridge::running(Kind::Mic));
                shared(|s| s.status = Some(st));
                ticks = 0;
            }
            ticks += 1;
            std::thread::sleep(Duration::from_millis(250));
        }
    });
}

/// Setup with progress shown in the hero card.
fn setup_then(open: bool) -> Result<String, String> {
    let o = app::require(orb::detect_orb())?;
    let c = cfg();
    app::setup(&o, &c, &mut |ev| match ev {
        provision::Event::Step { index, total, title, skipped } => {
            let p = (index as f64 + if skipped { 1.0 } else { 0.0 }) / total as f64;
            shared(|s| {
                s.progress = Some(p);
                s.message = format!("Setting up, step {} of {total}: {title}{}", index + 1, if skipped { "" } else { "…" });
            });
            log(&format!("step {}/{total} {title} skipped={skipped}", index + 1));
        }
        provision::Event::Line(l) => log(l),
    })?;
    if !open {
        return Ok("Setup complete.".into());
    }
    shared(|s| {
        s.progress = None;
        s.message = "Opening GNOME…".into();
    });
    app::open_window(&o, &c.machine)?;
    Ok(String::new())
}

// ---------- actions and labels ----------

mod act {
    pub const LAUNCH: isize = 1;
    pub const CLOSE: isize = 2;
    pub const START_STOP: isize = 3;
    pub const DELETE: isize = 5;
    pub const FINDER: isize = 6;
    pub const LOG: isize = 7;
    pub const SNAPSHOT: isize = 9;
    pub const RESTORE: isize = 10;
    pub const EXPORT: isize = 11;
    pub const CAMERA: isize = 12;
    pub const MIC: isize = 13;
    pub const IMMERSIVE: isize = 14;
    pub const KEYBOARD: isize = 15;
    pub const DARK: isize = 16;
    pub const LARGE_TEXT: isize = 17;
    pub const AUTOSTART: isize = 18;
    pub const LOGIN: isize = 19;
    pub const LAUNCH_ON_OPEN: isize = 20;
    pub const RESOURCES: isize = 21;
    pub const REPAIR: isize = 22;
    pub const FULLSCREEN: isize = 24;
    pub const UPDATE: isize = 25;
    pub const CMD_CAPTURE: isize = 26;
    pub const CHROME_IMPORT: isize = 27;
    pub const T3_IMPORT: isize = 28;
    pub const SSH_IMPORT: isize = 29;
    pub const GH_IMPORT: isize = 30;
    pub const UPDATE_CHECK: isize = 31;
    pub const DOWNLOAD: isize = 32;
    pub const SHOW_WINDOW: isize = 23;
    pub const EXTRA: isize = 100; // + index into EXTRAS
}

mod lbl {
    pub const STATUS: isize = 1;
    pub const DETAIL: isize = 2;
    pub const KEYBOARD: isize = 3;
    pub const RESOURCES: isize = 4;
    pub const MACHINE: isize = 5;
    pub const SNAPSHOTS: isize = 6;
    pub const SETUP: isize = 7;
    pub const HOST: isize = 8;
    pub const IP: isize = 9;
    pub const LINUX_FILES: isize = 10;
    pub const CMD: isize = 11;
    pub const NEW_VERSION: isize = 12;
}

/// (title, SF Symbol, tile color)
type Page = (&'static str, &'static str, fn() -> Retained<NSColor>);
const PAGES: &[Page] = &[
    ("Home", "house.fill", NSColor::systemBlueColor),
    ("Apps", "square.grid.2x2.fill", NSColor::systemOrangeColor),
    ("Permissions", "hand.raised.fill", NSColor::systemBlueColor),
    ("Sharing", "folder.fill", NSColor::systemTealColor),
    ("Network", "network", NSColor::systemBlueColor),
    ("Machine", "cpu.fill", NSColor::systemPurpleColor),
    ("Startup", "power", NSColor::systemGrayColor),
];

const W: f64 = 960.0;
const H: f64 = 680.0;
const SIDEBAR: f64 = 240.0;
const CARD: f64 = 640.0;

#[derive(Default)]
struct Ui {
    window: Option<Retained<NSWindow>>,
    pages: Vec<Retained<NSStackView>>,
    page_title: Option<Retained<NSTextField>>,
    sidebar: Vec<(Retained<NSStackView>, Retained<NSTextField>)>,
    current: usize,
    labels: Vec<(isize, Retained<NSTextField>)>,
    switches: Vec<(isize, Retained<NSSwitch>)>,
    buttons: Vec<(isize, Retained<NSButton>)>,
    menu: Vec<(isize, Retained<NSMenuItem>)>,
    launch: Option<Retained<NSButton>>,
    bar: Option<Retained<NSProgressIndicator>>,
    snapshots: Option<Retained<NSPopUpButton>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GnomacController"]
    #[ivars = RefCell<Ui>]
    struct Controller;

    impl Controller {
        #[unsafe(method(act:))]
        fn act(&self, sender: &NSControl) {
            self.handle(sender.tag());
        }

        #[unsafe(method(menuAct:))]
        fn menu_act(&self, sender: &NSMenuItem) {
            self.handle(sender.tag());
        }

        #[unsafe(method(page:))]
        fn page(&self, g: &NSGestureRecognizer) {
            let Some(v) = g.view() else { return };
            let i = self.ivars().borrow().sidebar.iter().position(|(b, _)| Retained::as_ptr(b).cast::<NSView>() == Retained::as_ptr(&v));
            if let Some(i) = i {
                self.show_page(i);
            }
        }

        #[unsafe(method(tick:))]
        fn tick(&self, _t: &NSTimer) {
            let visible = self.ivars().borrow().window.as_ref().is_some_and(|w| w.isVisible() && !w.isMiniaturized());
            VISIBLE.store(visible, Ordering::SeqCst);
            keys::tap::tick(&cfg(), log);
            let tag = ACCESS_READY.swap(0, Ordering::SeqCst);
            if tag != 0 {
                self.show();
                self.handle(tag);
            }
            self.offer_setup_upgrade();
            self.redraw();
        }
    }

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSApplicationDelegate for Controller {
        /// gnomac://settings[/page], gnomac://fullscreen, gnomac://update (opened from GNOME with `mac open`).
        /// Any app or web page can open these, so nothing runs without the user seeing it: update asks first.
        #[unsafe(method(application:openURLs:))]
        fn open_urls(&self, _app: &NSApplication, urls: &NSArray<NSURL>) {
            for u in urls.iter() {
                let u = u.absoluteString().map(|s| s.to_string()).unwrap_or_default();
                let path = u.strip_prefix("gnomac://").unwrap_or("").trim_end_matches('/');
                let (what, page) = path.split_once('/').unwrap_or((path, ""));
                log(&format!("url: {what}"));
                match what {
                    "settings" => {
                        self.show();
                        let i = PAGES.iter().position(|p| p.0.eq_ignore_ascii_case(page)).unwrap_or(0);
                        self.show_page(i);
                    }
                    "fullscreen" => self.handle(act::FULLSCREEN),
                    "update" => {
                        self.show();
                        if confirm(MainThreadMarker::from(self), "Update the Linux system?", "Gnomac takes a snapshot, then updates Fedora and Flatpak apps.", "Update") {
                            self.handle(act::UPDATE);
                        }
                    }
                    _ => {}
                }
            }
        }

        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopen(&self, _app: &NSApplication, _visible: bool) -> bool {
            self.show();
            true
        }
    }
);

fn ns(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}

fn confirm(mtm: MainThreadMarker, title: &str, text: &str, ok: &str) -> bool {
    let a = NSAlert::new(mtm);
    a.setMessageText(&ns(title));
    a.setInformativeText(&ns(text));
    a.setAlertStyle(NSAlertStyle::Warning);
    a.addButtonWithTitle(&ns(ok));
    a.addButtonWithTitle(&ns("Cancel"));
    a.runModal() == NSAlertFirstButtonReturn
}

/// macOS keeps Chrome's data behind Full Disk Access, and that list only takes apps added by hand. So: show Gnomac
/// in Finder (to drag in), open the pane, and watch for the permission; the tick reopens the import when it lands.
fn guide_full_disk_access(mtm: MainThreadMarker, then: isize) {
    if !confirm(
        mtm,
        "Let Gnomac read Mac Chrome's data", // T3's web settings live in Chrome too
        "macOS protects Chrome's data with Full Disk Access. Click Open Settings, then:\n\n\
         1. Drag Gnomac from the Finder window into the Full Disk Access list (or click + and choose Gnomac).\n\
         2. Make sure its switch is on.\n\
         3. If macOS offers Quit & Reopen, click it, then click Import… again.\n\n\
         Otherwise Gnomac notices the permission and continues the import by itself.",
        "Open Settings",
    ) {
        return;
    }
    if let Some(app) =
        std::env::current_exe().ok().and_then(|e| e.ancestors().nth(3).map(|p| p.to_path_buf())).filter(|p| p.extension().is_some_and(|x| x == "app"))
    {
        let _ = std::process::Command::new("/usr/bin/open").arg("-R").arg(app).status();
    }
    let _ = std::process::Command::new("/usr/bin/open").arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles").status();
    std::thread::spawn(move || {
        for _ in 0..600 {
            std::thread::sleep(Duration::from_secs(1));
            if crate::chrome::profiles().is_ok() {
                log("full disk access granted: reopening the import");
                return ACCESS_READY.store(then, Ordering::SeqCst);
            }
        } // ponytail: gives up after 10 minutes; Import… starts over
    });
}

fn toggle(c: &mut Config, tag: isize) {
    match tag {
        act::IMMERSIVE => c.immersive ^= true,
        act::KEYBOARD => c.keyboard_match ^= true,
        act::CMD_CAPTURE => c.cmd_capture ^= true,
        act::DARK => c.dark ^= true,
        act::LARGE_TEXT => c.large_text ^= true,
        act::AUTOSTART => c.autostart ^= true,
        act::LAUNCH_ON_OPEN => c.launch_on_open ^= true,
        act::UPDATE_CHECK => c.update_check ^= true,
        _ => {}
    }
}

const CPU: &[u64] = &[0, 2, 4, 6, 8];
const MEM_GB: &[u64] = &[0, 4, 8, 12, 16];
const DISK_GB: &[u64] = &[0, 64, 128, 256];

fn resources_text(r: Option<Resources>) -> String {
    let Some(r) = r else { return "Unknown".into() };
    let cpu = if r.cpu == 0 { "Automatic CPU".into() } else { format!("{} processor cores", r.cpu) };
    let mem = if r.memory_mib == 0 { "automatic memory".into() } else { format!("{} GiB memory", r.memory_mib / 1024) };
    let disk = if r.disk_bytes == 0 { "no disk limit".into() } else { format!("{} GiB disk", r.disk_bytes >> 30) };
    format!("{cpu} · {mem} · {disk}")
}

impl Controller {
    fn mtm(&self) -> MainThreadMarker {
        MainThreadMarker::from(self)
    }

    fn show(&self) {
        if let Some(w) = &self.ivars().borrow().window {
            w.makeKeyAndOrderFront(None);
        }
        NSApplication::sharedApplication(self.mtm()).activate();
    }

    fn show_page(&self, i: usize) {
        let mut ui = self.ivars().borrow_mut();
        ui.current = i;
        for (n, p) in ui.pages.iter().enumerate() {
            p.setHidden(n != i);
        }
        if let Some(t) = &ui.page_title {
            t.setStringValue(&ns(PAGES[i].0));
        }
        for (n, (b, l)) in ui.sidebar.iter().enumerate() {
            let on = n == i;
            let (fill, text) = if on { (NSColor::controlAccentColor(), NSColor::whiteColor()) } else { (NSColor::clearColor(), NSColor::labelColor()) };
            style(b, &fill, 8.0, false);
            l.setTextColor(Some(&text));
        }
    }

    /// A newer Gnomac changed setup and the running machine was set up by an older one (some steps current, not
    /// all): ask once per launch, then run only the changed steps and restart GNOME if it was open.
    fn offer_setup_upgrade(&self) {
        if UPGRADE_ASKED.load(Ordering::SeqCst) {
            return;
        }
        let (st, busy) = shared(|s| (s.status.clone(), s.busy.is_some()));
        let Some(st) = st else { return };
        let Some((done, total)) = st.setup else { return };
        // only after an app update: drift on the same version (a mutter update) shows in the status instead
        if busy || !st.running() || done == 0 || done == total || st.setup_by.as_deref() == Some(env!("CARGO_PKG_VERSION")) {
            return;
        }
        UPGRADE_ASKED.store(true, Ordering::SeqCst);
        self.show();
        let a = NSAlert::new(self.mtm());
        a.setMessageText(&ns("Update the GNOME machine for this version of Gnomac?"));
        a.setInformativeText(&ns(&format!(
            "This version of Gnomac changes how the machine \"{}\" is set up ({done} of {total} setup steps are current). \
             Updating runs only the changed steps, usually in seconds. If GNOME is open, it then restarts: save your \
             work in open apps first.\n\nLater: Gnomac asks again next time, or use Repair in Settings → Machine.",
            cfg().machine
        )));
        a.addButtonWithTitle(&ns("Update Now"));
        a.addButtonWithTitle(&ns("Later"));
        if a.runModal() != NSAlertFirstButtonReturn {
            log("setup upgrade: later");
            return;
        }
        let reopen = st.window;
        work("Updating the machine's setup", move || {
            let r = setup_then(false)?;
            if reopen {
                let (o, m) = (app::require(orb::detect_orb())?, cfg().machine);
                app::close_window(&o, &m)?;
                app::open_window(&o, &m)?;
            }
            Ok(r)
        });
    }

    fn handle(&self, tag: isize) {
        let mtm = self.mtm();
        let mut c = cfg();
        let st = shared(|s| s.status.clone()).unwrap_or_default();
        let m = c.machine.clone();
        let orb = st.orb();
        macro_rules! with_orb {
            ($what:expr, |$o:ident, $m:ident| $body:expr) => {{
                if let Some($o) = orb.clone() {
                    let $m = m.clone();
                    work($what, move || $body);
                }
            }};
        }
        match tag {
            act::LAUNCH => match &st.orb {
                Some(Detect::Ready { .. }) if st.set_up() => with_orb!("Opening GNOME", |o, m| app::open_window(&o, &m).map(|_| String::new())),
                Some(Detect::Ready { .. }) => work("Setting up GNOME", || setup_then(true)),
                _ => {
                    let _ = std::process::Command::new("/usr/bin/open").arg(orb::DOWNLOAD_URL).spawn();
                }
            },
            act::REPAIR => work("Checking the setup", || setup_then(false)),
            act::UPDATE => work("Updating the system", || {
                let o = app::require(orb::detect_orb())?;
                app::update(&o, &cfg(), &mut |ev| match ev {
                    provision::Event::Step { index, total, title, .. } => {
                        shared(|s| s.message = format!("Updating, then checking setup {} of {total}: {title}", index + 1))
                    }
                    provision::Event::Line(l) => {
                        log(l);
                        shared(|s| s.message = format!("Updating: {}", l.chars().take(80).collect::<String>()));
                    }
                })
            }),
            act::CHROME_IMPORT => {
                let mtm = MainThreadMarker::from(self);
                let profiles = crate::chrome::profiles();
                let a = NSAlert::new(mtm);
                a.setMessageText(&ns("Import from Mac Chrome"));
                let profiles = match profiles {
                    Ok(p) if !p.is_empty() => p,
                    Err(e) if e == crate::chrome::BLOCKED => return guide_full_disk_access(mtm, act::CHROME_IMPORT),
                    r => {
                        a.setInformativeText(&ns(r.err().as_deref().unwrap_or("No Chrome profile found on this Mac.")));
                        a.runModal();
                        return;
                    }
                };
                a.setInformativeText(&ns("Copies the profile's cookies (your signed-in sessions), saved passwords, bookmarks and history into Chrome \
                    in GNOME, replacing what is there (kept as \"…before-import\" files). Quit Chrome in GNOME first; Mac Chrome can stay open.\n\n\
                    macOS asks whether Gnomac may use Chrome's key from your Keychain: allow it. In Linux, the imported passwords and \
                    cookies are protected only by the machine's file permissions (Linux Chrome's built-in key), not by a keyring.\n\n\
                    Some sites tie a sign-in to the device (Google's device-bound sessions, banks) and will still ask you to sign in."));
                let pick = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::new(NSPoint::new(0., 0.), NSSize::new(260., 26.)), false);
                for (dir, name) in &profiles {
                    pick.addItemWithTitle(&ns(&format!("{name} ({dir})")));
                }
                a.setAccessoryView(Some(&pick));
                a.addButtonWithTitle(&ns("Import"));
                a.addButtonWithTitle(&ns("Cancel"));
                if a.runModal() != NSAlertFirstButtonReturn {
                    return;
                }
                let p = profiles[pick.indexOfSelectedItem().max(0) as usize].0.clone();
                with_orb!("Importing from Mac Chrome", |o, m| crate::chrome::import(&o, &m, &p).map(|s| format!("Imported {s}. Open Chrome in GNOME.")))
            }
            act::SSH_IMPORT => with_orb!("Linking SSH keys", |o, m| crate::dotfiles::ssh(&o, &m).map(|s| format!("Imported {s}."))),
            act::GH_IMPORT => {
                if confirm(
                    MainThreadMarker::from(self),
                    "Import GitHub CLI",
                    "Installs gh in Linux, copies your gh settings, and signs it in to github.com \
                    with your Mac's gh login. macOS asks whether Gnomac may read that login from your Keychain: allow it. In Linux the \
                    login is kept by gh (in the keyring, or its config file).",
                    "Import",
                ) {
                    with_orb!("Importing GitHub CLI", |o, m| crate::dotfiles::gh(&o, &m).map(|s| format!("Imported {s}.")))
                }
            }
            act::T3_IMPORT => {
                let mtm = MainThreadMarker::from(self);
                if let Err(e) = crate::chrome::profiles()
                    && e == crate::chrome::BLOCKED
                {
                    return guide_full_disk_access(mtm, act::T3_IMPORT);
                }
                if confirm(
                    mtm,
                    "Import from Mac T3",
                    "Copies your T3 web app preferences (app.t3.codes in Mac Chrome): labs, threads, composer, \
                    sidebar, fonts and more, into T3 Code in GNOME. Quit T3 Code in GNOME first. The old settings stay as \
                    client-settings.json.before-import.\n\nModels and providers live on the T3 server you connect to and come with it.",
                    "Import",
                ) {
                    with_orb!("Importing T3 settings", |o, m| crate::t3::import(&o, &m).map(|s| format!("Imported {s}. Open T3 Code in GNOME.")))
                }
            }
            act::FULLSCREEN if !keys::tap::trusted() => {
                // Real macOS full screen needs Accessibility; without it, say how to do it by hand.
                if confirm(
                    MainThreadMarker::from(self),
                    "Make GNOME full screen from the Mac",
                    "OrbStack's window has no full screen command of its own, so Gnomac switches it through Accessibility. \
                     Turn Gnomac on in System Settings → Privacy & Security → Accessibility, then try again. Immersive Mode \
                     then also opens GNOME in full screen.",
                    "Allow Accessibility…",
                ) {
                    keys::tap::ask_permission();
                }
            }
            act::FULLSCREEN => with_orb!("Switching full screen", |o, m| app::toggle_fullscreen(&o, &m).map(|_| String::new())),
            act::CLOSE => with_orb!("Closing GNOME", |o, m| app::close_window(&o, &m).map(|_| "GNOME closed.".into())),
            act::START_STOP if st.running() => with_orb!("Stopping the machine", |o, m| app::stop_machine(&o, &m).map(|_| "Machine stopped.".into())),
            act::START_STOP => with_orb!("Starting the machine", |o, m| o.run(&["start", &m]).map(|_| "Machine started.".into())),
            act::DELETE => {
                let text =
                    format!("Everything inside '{m}' is lost: installed apps, settings and the Linux home, and its snapshots. Your Mac files are not touched.");
                if confirm(mtm, &format!("Delete the machine '{m}'?"), &text, "Delete") {
                    with_orb!("Deleting the machine", |o, m| app::delete(&o, &m).map(|_| "Machine deleted.".into()));
                }
            }
            act::FINDER => app::open_path(&orb::mac_dir_of(&m)),
            act::DOWNLOAD => {
                let _ = std::process::Command::new("/usr/bin/open").arg(app::RELEASES).spawn();
            }
            act::LOG => {
                let _ = std::process::Command::new("/usr/bin/open").args(["-a", "Console"]).arg(app::log_path()).spawn();
            }
            act::SNAPSHOT => with_orb!("Taking a snapshot", |o, m| o.run(&["snapshot", "create", &m]).map(|_| "Snapshot taken.".into())),
            act::RESTORE => {
                let name = self.ivars().borrow().snapshots.as_ref().and_then(|p| p.titleOfSelectedItem()).map(|s| s.to_string()).unwrap_or_default();
                let name = name.split("  (").next().unwrap_or_default().to_string();
                if name.is_empty() || st.snapshots.is_empty() {
                    return;
                }
                let text = format!(
                    "The machine stops, and everything in it is replaced by '{name}'. Changes since then are lost (take a snapshot first to keep them)."
                );
                if confirm(mtm, &format!("Restore '{m}' from '{name}'?"), &text, "Restore") {
                    with_orb!("Restoring the snapshot", |o, m| o
                        .run(&["snapshot", "restore", "-f", &m, &name])
                        .map(|_| "Restored. Launch GNOME to start it.".into()));
                }
            }
            act::EXPORT => with_orb!("Exporting a full backup (the machine pauses meanwhile)", |o, m| {
                let f = app::export(&o, &m)?;
                app::open_path(&app::backup_dir());
                Ok(format!("Backup written: {}", f.display()))
            }),
            act::CAMERA | act::MIC => {
                let k = if tag == act::CAMERA { Kind::Camera } else { Kind::Mic };
                let on = if k == Kind::Camera { st.camera } else { st.mic };
                with_orb!(if on { "Turning the bridge off" } else { "Turning the bridge on" }, |o, _m| {
                    let mut c = cfg();
                    app::set_bridge(&o, &mut c, k, !on)?;
                    Ok(if on { "Bridge off.".into() } else { "Bridge on. macOS asks once for camera/microphone permission for Gnomac.".into() })
                })
            }
            act::IMMERSIVE | act::KEYBOARD | act::CMD_CAPTURE | act::DARK | act::LARGE_TEXT | act::AUTOSTART | act::LAUNCH_ON_OPEN | act::UPDATE_CHECK => {
                toggle(&mut c, tag);
                if let Err(e) = c.save() {
                    shared(|s| s.message = format!("⚠️ Settings not saved: {e}"));
                }
                if tag == act::CMD_CAPTURE && c.cmd_capture && !keys::tap::trusted() {
                    keys::tap::ask_permission();
                }
                if tag == act::UPDATE_CHECK {
                    REFRESH.store(true, Ordering::SeqCst);
                } else if tag != act::LAUNCH_ON_OPEN && tag != act::CMD_CAPTURE && st.running() {
                    with_orb!("Applying", |o, _m| app::apply_prefs(&o, &c).map(|_| String::new()));
                }
            }
            act::LOGIN => {
                if let Err(e) = app::set_login_item(!st.login_item) {
                    shared(|s| s.message = format!("⚠️ {e}"));
                }
                REFRESH.store(true, Ordering::SeqCst);
            }
            act::RESOURCES => self.configure_resources(st.resources.unwrap_or_default(), st.running()),
            act::SHOW_WINDOW => self.show(),
            t if (act::EXTRA..act::EXTRA + EXTRAS.len() as isize).contains(&t) => {
                let id = EXTRAS[(t - act::EXTRA) as usize].0;
                let adding = !c.extras.iter().any(|e| e == id);
                if adding {
                    c.extras.push(id.to_string())
                } else {
                    c.extras.retain(|e| e != id)
                }
                if let Err(e) = c.save() {
                    shared(|s| s.message = format!("⚠️ Settings not saved: {e}"));
                }
                if adding && st.machine.is_some() {
                    work("Installing", || setup_then(false));
                }
                REFRESH.store(true, Ordering::SeqCst);
            }
            _ => {}
        }
        self.redraw();
    }

    fn configure_resources(&self, cur: Resources, running: bool) {
        let mtm = self.mtm();
        let popup = |items: Vec<String>, sel: usize| {
            let p = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), NSRect::ZERO, false);
            items.iter().for_each(|i| p.addItemWithTitle(&ns(i)));
            p.selectItemAtIndex(sel as isize);
            p
        };
        let idx = |v: &[u64], x: u64| v.iter().position(|y| *y == x).unwrap_or(0);
        let cpu = popup(CPU.iter().map(|c| if *c == 0 { "Automatic".into() } else { format!("{c} cores") }).collect(), idx(CPU, cur.cpu));
        let mem = popup(MEM_GB.iter().map(|g| if *g == 0 { "Automatic".into() } else { format!("{g} GiB") }).collect(), idx(MEM_GB, cur.memory_mib / 1024));
        let disk = popup(DISK_GB.iter().map(|g| if *g == 0 { "No limit".into() } else { format!("{g} GiB") }).collect(), idx(DISK_GB, cur.disk_bytes >> 30));
        let col = |l: &str, p: &NSPopUpButton| vstack(mtm, &[&label(mtm, l, 11.0, false, Some(NSColor::secondaryLabelColor())), p], 4.0);
        let acc = hstack(mtm, &[&col("Processor", &cpu), &col("Memory", &mem), &col("Disk limit", &disk)], 12.0);
        acc.setFrameSize(NSSize::new(380.0, 50.0));
        let a = NSAlert::new(mtm);
        a.setMessageText(&ns("Machine resources"));
        a.setInformativeText(&ns(
            "Limits for this Linux machine inside OrbStack. Automatic shares what OrbStack has. Changes apply when the machine restarts.",
        ));
        a.setAccessoryView(Some(&acc));
        a.addButtonWithTitle(&ns(if running { "Save and Restart" } else { "Save" }));
        a.addButtonWithTitle(&ns("Cancel"));
        if a.runModal() != NSAlertFirstButtonReturn {
            return;
        }
        let r = Resources {
            cpu: CPU[cpu.indexOfSelectedItem().max(0) as usize],
            memory_mib: MEM_GB[mem.indexOfSelectedItem().max(0) as usize] * 1024,
            disk_bytes: DISK_GB[disk.indexOfSelectedItem().max(0) as usize] << 30,
        };
        let Some(o) = orb::detect_orb() else { return };
        let m = cfg().machine;
        work("Saving resources", move || {
            o.set_resources(&m, r)?;
            if running {
                o.run(&["restart", &m])?;
            }
            Ok("Resources saved.".into())
        });
    }

    fn redraw(&self) {
        let ui = self.ivars().borrow();
        let (st, busy, progress, message, update) = shared(|s| (s.status.clone(), s.busy.clone(), s.progress, s.message.clone(), s.update.clone()));
        let c = Config::load();
        let st = st.unwrap_or_default();
        let ready = st.orb().is_some();
        let exists = st.machine.is_some();
        let running = st.running();
        let set_up = st.set_up();
        let idle = busy.is_none();

        // hero
        let status = if !message.is_empty() && (busy.is_some() || message.starts_with('⚠')) {
            message.clone()
        } else {
            match &st.orb {
                None => "Checking for OrbStack…".into(),
                Some(Detect::NotInstalled) => "Needs OrbStack, the free Linux runtime for Macs. Install it, open it once, and come back.".into(),
                Some(Detect::TooOld(v)) => format!("OrbStack {v} is too old: 2.3.0 or newer adds the GPU and Linux windows. Update it from its menu."),
                Some(Detect::NoCli) => "OrbStack's command-line tool is missing: reinstall OrbStack.".into(),
                Some(Detect::Ready { .. }) if st.window => "GNOME is open".into(),
                Some(Detect::Ready { .. }) if !exists => "Not set up yet: one click installs GNOME (about 5–10 minutes)".into(),
                Some(Detect::Ready { .. }) if running && st.viewer_stale => "Fedora updated GNOME's window system: Repair to rebuild the viewer".into(),
                Some(Detect::Ready { .. }) if running && !set_up => "Setup incomplete or outdated: click to finish it".into(),
                Some(Detect::Ready { .. }) => "Ready to launch".into(),
            }
        };
        let detail = match (&st.orb, &st.machine) {
            (Some(Detect::Ready { version, .. }), Some(mm)) => format!(
                "{}Fedora {} · machine '{}' · OrbStack {version}{}",
                st.gnome_version.as_ref().map(|v| format!("GNOME {v} · ")).unwrap_or_default(),
                mm.version,
                mm.name,
                update.as_ref().map(|v| format!(" · Gnomac {v} is available: Settings → Startup")).unwrap_or_default()
            ),
            (Some(Detect::Ready { version, .. }), None) => format!("GNOME on Fedora · OrbStack {version}"),
            _ => "GNOME on Fedora, run by OrbStack".into(),
        };
        let machine_line = match &st.machine {
            None => format!("'{}' does not exist yet", c.machine),
            Some(mm) => {
                format!("{} · Fedora {} · {} on disk", if running { "Running" } else { mm.state.as_str() }, mm.version, orb::human_bytes(mm.disk_bytes))
            }
        };
        let keyboard = match (&st.mac_layout, c.keyboard_match) {
            (_, false) => "Off: Linux keeps its own layout".to_string(),
            (Some(n), true) => match app::xkb_for_mac_layout(n) {
                Some((_, name)) => format!("Linux types like this Mac: {name} (Mac variant)"),
                None => format!("The Mac's layout ({n}) has no Linux match yet; Linux keeps its own"),
            },
            (None, true) => "Follows the Mac's keyboard layout".into(),
        };
        let snaps = match st.snapshots.len() {
            0 => "Instant copy-on-write snapshots. None yet.".to_string(),
            n => format!("{n} snapshot{}; latest {}", if n == 1 { "" } else { "s" }, st.snapshots.last().map(|s| s.created.as_str()).unwrap_or("")),
        };
        let setup = match st.setup {
            Some((d, t)) if d == t => format!("All {t} setup steps current"),
            Some((d, t)) => format!("{d} of {t} setup steps current"),
            None if exists => "Start the machine to check".into(),
            None => "Not set up".into(),
        };
        let host = format!("{}.orb.local: Linux services are reachable from the Mac by this name", c.machine);
        let ip =
            st.machine.as_ref().map(|m| if m.ip4.is_empty() { "No address (machine stopped)".into() } else { format!("IPv4 {}", m.ip4) }).unwrap_or_default();
        for (k, l) in &ui.labels {
            let t = match *k {
                lbl::STATUS => status.as_str(),
                lbl::DETAIL => detail.as_str(),
                lbl::KEYBOARD => keyboard.as_str(),
                lbl::CMD => &keys::tap::status(&c),
                lbl::MACHINE => machine_line.as_str(),
                lbl::SNAPSHOTS => snaps.as_str(),
                lbl::SETUP => setup.as_str(),
                lbl::HOST => host.as_str(),
                lbl::IP => ip.as_str(),
                lbl::RESOURCES => &resources_text(st.resources),
                lbl::LINUX_FILES => &format!("~/OrbStack/{} on the Mac", c.machine),
                lbl::NEW_VERSION => &match (&update, c.update_check) {
                    (Some(v), _) => format!("Gnomac {v} is available (you have {}).", env!("CARGO_PKG_VERSION")),
                    (None, true) => format!("Gnomac {} is the latest version.", env!("CARGO_PKG_VERSION")),
                    (None, false) => format!("Gnomac {}. Checking is off.", env!("CARGO_PKG_VERSION")),
                },
                _ => continue,
            };
            if l.stringValue().to_string() != t {
                l.setStringValue(&ns(t));
            }
        }
        if let Some(b) = &ui.launch {
            let (title, icon) = match &st.orb {
                Some(Detect::Ready { .. }) if st.window => ("Show GNOME", "macwindow"),
                Some(Detect::Ready { .. }) if set_up || (exists && !running) => ("Launch GNOME", "play.fill"),
                Some(Detect::Ready { .. }) => ("Set Up GNOME", "arrow.down.circle.fill"),
                _ => ("Get OrbStack", "arrow.up.right.square.fill"),
            };
            b.setTitle(&ns(title));
            b.setImage(symbol(icon, 14.0).as_deref());
            b.setEnabled(idle);
        }
        if let Some(bar) = &ui.bar {
            bar.setHidden(progress.is_none());
            bar.setDoubleValue(progress.unwrap_or(0.0) * 100.0);
        }
        let on = |k: isize| match k {
            act::IMMERSIVE => c.immersive,
            act::KEYBOARD => c.keyboard_match,
            act::CMD_CAPTURE => c.cmd_capture,
            act::DARK => c.dark,
            act::LARGE_TEXT => c.large_text,
            act::AUTOSTART => c.autostart,
            act::LAUNCH_ON_OPEN => c.launch_on_open,
            act::UPDATE_CHECK => c.update_check,
            act::LOGIN => st.login_item,
            act::CAMERA => st.camera,
            act::MIC => st.mic,
            k => EXTRAS.get((k - act::EXTRA) as usize).is_some_and(|(id, _)| c.extras.iter().any(|e| e == id)),
        };
        for (k, sw) in &ui.switches {
            sw.setState(if on(*k) { NSControlStateValueOn } else { NSControlStateValueOff });
            let bridge = *k == act::CAMERA || *k == act::MIC;
            sw.setEnabled(idle && (*k == act::LOGIN || *k == act::LAUNCH_ON_OPEN || *k == act::UPDATE_CHECK || ready) && (!bridge || (running && set_up)));
        }
        for (k, b) in &ui.buttons {
            let en = match *k {
                act::LOG | act::FINDER => *k == act::LOG || exists,
                act::START_STOP => {
                    b.setTitle(&ns(if running { "Stop" } else { "Start" }));
                    ready && idle && exists
                }
                act::RESTORE => ready && idle && !st.snapshots.is_empty(),
                act::CLOSE => ready && idle && st.window,
                act::REPAIR => ready && idle,
                act::DOWNLOAD => update.is_some(),
                _ => ready && idle && exists,
            };
            b.setEnabled(en);
        }
        for (k, it) in &ui.menu {
            let (en, state) = match *k {
                act::LAUNCH => (ready && idle, false),
                act::CLOSE | act::FULLSCREEN => (ready && idle && st.window, false),
                act::UPDATE => (idle && running && set_up, false),
                act::CAMERA => (idle && running && set_up, st.camera),
                act::MIC => (idle && running && set_up, st.mic),
                _ => (true, false),
            };
            it.setEnabled(en);
            it.setState(if state { NSControlStateValueOn } else { NSControlStateValueOff });
        }
        if let Some(p) = &ui.snapshots {
            let mut names: Vec<String> = st.snapshots.iter().rev().map(|s| format!("{}  ({})", s.name, s.created)).collect();
            if names.is_empty() {
                names.push("No snapshots".into());
            }
            let cur: Vec<String> = (0..p.numberOfItems()).map(|i| p.itemTitleAtIndex(i).to_string()).collect();
            if cur != names {
                p.removeAllItems();
                names.iter().for_each(|n| p.addItemWithTitle(&ns(n)));
            }
            p.setEnabled(!st.snapshots.is_empty());
        }
    }
}

// ---------- view helpers ----------

fn symbol(name: &str, size: f64) -> Option<Retained<NSImage>> {
    let img = NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(name), None)?;
    let conf = NSImageSymbolConfiguration::configurationWithPointSize_weight(size, unsafe { NSFontWeightSemibold });
    img.imageWithSymbolConfiguration(&conf)
}

fn label(mtm: MainThreadMarker, text: &str, size: f64, bold: bool, color: Option<Retained<NSColor>>) -> Retained<NSTextField> {
    let l = NSTextField::wrappingLabelWithString(&ns(text), mtm);
    let font = if bold { NSFont::boldSystemFontOfSize(size) } else { NSFont::systemFontOfSize(size) };
    l.setFont(Some(&font));
    if let Some(c) = color {
        l.setTextColor(Some(&c));
    }
    l.setSelectable(false);
    l
}

fn stack(mtm: MainThreadMarker, views: &[&NSView], spacing: f64, o: NSUserInterfaceLayoutOrientation) -> Retained<NSStackView> {
    let s = NSStackView::stackViewWithViews(&NSArray::from_slice(views), mtm);
    s.setOrientation(o);
    s.setSpacing(spacing);
    s
}

fn vstack(mtm: MainThreadMarker, views: &[&NSView], spacing: f64) -> Retained<NSStackView> {
    let s = stack(mtm, views, spacing, NSUserInterfaceLayoutOrientation::Vertical);
    s.setAlignment(NSLayoutAttribute::Leading);
    s
}

fn hstack(mtm: MainThreadMarker, views: &[&NSView], spacing: f64) -> Retained<NSStackView> {
    stack(mtm, views, spacing, NSUserInterfaceLayoutOrientation::Horizontal)
}

fn size(v: &NSView, w: Option<f64>, h: Option<f64>) {
    if let Some(w) = w {
        v.widthAnchor().constraintEqualToConstant(w).setActive(true);
    }
    if let Some(h) = h {
        v.heightAnchor().constraintEqualToConstant(h).setActive(true);
    }
}

/// Give `v` a rounded, filled (optionally bordered) backing layer. The view keeps its own auto-layout size.
fn style(v: &NSView, fill: &NSColor, radius: f64, border: bool) {
    v.setWantsLayer(true);
    let Some(layer) = v.layer() else { return };
    let cg = |c: &NSColor| -> *mut std::ffi::c_void { unsafe { msg_send![c, CGColor] } };
    let layer: &AnyObject = layer.as_ref();
    unsafe {
        let _: () = msg_send![layer, setCornerRadius: radius];
        let _: () = msg_send![layer, setBackgroundColor: cg(fill)];
        let _: () = msg_send![layer, setBorderWidth: if border { 1.0f64 } else { 0.0 }];
        let _: () = msg_send![layer, setBorderColor: cg(&NSColor::separatorColor())];
    }
}

/// Colored rounded square with a white SF Symbol, like System Settings.
fn tile(mtm: MainThreadMarker, sym: &str, color: &NSColor, side: f64) -> Retained<NSImageView> {
    let iv = NSImageView::new(mtm);
    if let Some(img) = symbol(sym, side * 0.5) {
        iv.setImage(Some(&img));
    }
    iv.setContentTintColor(Some(&NSColor::whiteColor()));
    size(&iv, Some(side), Some(side));
    style(&iv, color, side * 0.24, false);
    iv
}

fn card(mtm: MainThreadMarker, rows: &[Retained<NSView>]) -> Retained<NSStackView> {
    let mut views: Vec<Retained<NSView>> = vec![];
    for (i, r) in rows.iter().enumerate() {
        if i > 0 {
            let sep = NSBox::new(mtm);
            sep.setBoxType(NSBoxType::Separator);
            size(&sep, Some(CARD - 72.0), None);
            let pad = hstack(mtm, &[&sep], 0.0);
            pad.setEdgeInsets(NSEdgeInsets { top: 0.0, left: 60.0, bottom: 0.0, right: 12.0 });
            views.push(pad.into_super());
        }
        views.push(r.clone());
    }
    let refs: Vec<&NSView> = views.iter().map(|v| v.as_ref()).collect();
    let s = vstack(mtm, &refs, 0.0);
    style(&s, &NSColor::colorWithWhite_alpha(0.5, 0.07), 12.0, true);
    size(&s, Some(CARD), None);
    s
}

struct Builder<'a> {
    mtm: MainThreadMarker,
    target: &'a AnyObject,
    ui: Ui,
}

impl Builder<'_> {
    fn lbl(&mut self, key: isize, l: &Retained<NSTextField>) {
        self.ui.labels.push((key, l.clone()));
    }

    fn switch(&mut self, tag: isize) -> Retained<NSView> {
        let s = NSSwitch::new(self.mtm);
        unsafe {
            s.setTarget(Some(self.target));
            s.setAction(Some(sel!(act:)));
        }
        s.setTag(tag);
        self.ui.switches.push((tag, s.clone()));
        s.into_super().into_super()
    }

    fn button(&mut self, title: &str, tag: isize) -> Retained<NSButton> {
        let b = unsafe { NSButton::buttonWithTitle_target_action(&ns(title), Some(self.target), Some(sel!(act:)), self.mtm) };
        b.setTag(tag);
        self.ui.buttons.push((tag, b.clone()));
        b
    }

    /// Icon tile, title, subtitle (optionally live-updated under `key`), and a control on the right.
    fn row(&mut self, sym: &str, color: Retained<NSColor>, title: &str, sub: &str, key: Option<isize>, control: Option<Retained<NSView>>) -> Retained<NSView> {
        let mtm = self.mtm;
        let t = label(mtm, title, 14.0, false, None);
        let s = label(mtm, sub, 12.0, false, Some(NSColor::secondaryLabelColor()));
        s.setPreferredMaxLayoutWidth(CARD - 250.0);
        if let Some(k) = key {
            self.lbl(k, &s);
        }
        let texts = vstack(mtm, &[&t, &s], 2.0);
        texts.setHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
        let ic = tile(mtm, sym, &color, 32.0);
        let mut v: Vec<&NSView> = vec![&ic, &texts];
        if let Some(c) = &control {
            v.push(c);
        }
        let r = hstack(mtm, &v, 14.0);
        r.setEdgeInsets(NSEdgeInsets { top: 12.0, left: 16.0, bottom: 12.0, right: 16.0 });
        size(&r, Some(CARD), None);
        r.into_super()
    }
}

fn section(mtm: MainThreadMarker, title: &str) -> Retained<NSView> {
    let l = label(mtm, title, 15.0, true, None);
    let s = hstack(mtm, &[&l], 0.0);
    s.setEdgeInsets(NSEdgeInsets { top: 14.0, left: 4.0, bottom: 0.0, right: 0.0 });
    s.into_super()
}

fn view<T: AsRef<NSView>>(v: &T) -> Retained<NSView> {
    v.as_ref().retain()
}

pub fn run() {
    let mtm = MainThreadMarker::new().expect("main thread");
    let c = cfg();
    let ns_app = NSApplication::sharedApplication(mtm);
    ns_app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            mtm.alloc(),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(W, H)),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::FullSizeContentView,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&ns("Gnomac"));
    window.setTitlebarAppearsTransparent(true);
    window.setTitleVisibility(NSWindowTitleVisibility::Hidden);

    let ctrl = mtm.alloc::<Controller>().set_ivars(RefCell::new(Ui::default()));
    let ctrl: Retained<Controller> = unsafe { msg_send![super(ctrl), init] };
    let target: &AnyObject = ctrl.as_ref();
    let mut b = Builder { mtm, target, ui: Ui::default() };

    // ----- Home -----
    let icon = NSImageView::new(mtm);
    if let Some(img) = ns_app.applicationIconImage() {
        icon.setImage(Some(&img));
    }
    size(&icon, Some(150.0), Some(150.0));
    let title = label(mtm, "Gnomac", 34.0, true, None);
    let status = label(mtm, "Checking for OrbStack…", 15.0, false, Some(NSColor::secondaryLabelColor()));
    status.setPreferredMaxLayoutWidth(400.0);
    b.lbl(lbl::STATUS, &status);
    let detail = label(mtm, "", 12.5, false, Some(NSColor::tertiaryLabelColor()));
    b.lbl(lbl::DETAIL, &detail);
    let launch = unsafe { NSButton::buttonWithTitle_target_action(&ns("Launch GNOME"), Some(target), Some(sel!(act:)), mtm) };
    launch.setTag(act::LAUNCH);
    launch.setKeyEquivalent(&ns("\r")); // default button: drawn in the accent color
    launch.setControlSize(NSControlSize::Large);
    launch.setImagePosition(NSCellImagePosition::ImageLeft);
    launch.setFont(Some(&NSFont::systemFontOfSize(15.0)));
    b.ui.launch = Some(launch.clone());
    let bar = NSProgressIndicator::new(mtm);
    bar.setIndeterminate(false);
    bar.setHidden(true);
    size(&bar, Some(220.0), None);
    b.ui.bar = Some(bar.clone());
    let launch_row = hstack(mtm, &[&launch, &bar], 14.0);
    let texts = vstack(mtm, &[&title, &status, &detail, &launch_row], 6.0);
    texts.setCustomSpacing_afterView(14.0, &detail);
    let hero_in = hstack(mtm, &[&icon, &texts], 26.0);
    hero_in.setEdgeInsets(NSEdgeInsets { top: 24.0, left: 24.0, bottom: 24.0, right: 24.0 });
    size(&hero_in, Some(CARD), None);
    style(&hero_in, &NSColor::colorWithWhite_alpha(0.5, 0.07), 14.0, true);
    let hero = hero_in;

    let layout_name = app::mac_layout().unwrap_or_else(|| "the Mac's".into());
    let quick = [
        {
            let s = b.switch(act::IMMERSIVE);
            b.row(
                "arrow.up.left.and.arrow.down.right",
                NSColor::blackColor(),
                "Immersive Mode",
                "GNOME opens filling the screen. Takes effect the next time it opens.",
                None,
                Some(s),
            )
        },
        {
            let s = b.switch(act::KEYBOARD);
            b.row(
                "keyboard.fill",
                NSColor::systemIndigoColor(),
                "Mac Keyboard Layout",
                &format!("Linux uses {layout_name} layout"),
                Some(lbl::KEYBOARD),
                Some(s),
            )
        },
        {
            let s = b.switch(act::CMD_CAPTURE);
            b.row("command", NSColor::systemOrangeColor(), "Cmd as Super in Full Screen", "", Some(lbl::CMD), Some(s))
        },
        {
            let s = b.switch(act::DARK);
            b.row("circle.lefthalf.filled", NSColor::darkGrayColor(), "Dark Style", "GNOME and its apps use the dark style.", None, Some(s))
        },
        {
            let bt = b.button("Configure…", act::RESOURCES);
            b.row("cpu", NSColor::systemPinkColor(), "Resources", "", Some(lbl::RESOURCES), Some(view(&bt)))
        },
    ];
    let home = vec![view(&hero), section(mtm, "Quick Settings"), view(&card(mtm, &quick))];

    // ----- Apps -----
    let mut app_rows = vec![];
    for (i, (id, name)) in EXTRAS.iter().enumerate() {
        let (sym, color, sub) = match *id {
            "chrome" => (
                "globe",
                NSColor::systemOrangeColor(),
                "Google's official arm64 build, kept up to date by dnf. GPU-accelerated; sees the Mac camera through the bridge.",
            ),
            _ => ("chevron.left.forwardslash.chevron.right", NSColor::systemGreenColor(), "The official arm64 AppImage, checksum-verified. Updates itself."),
        };
        let s = b.switch(act::EXTRA + i as isize);
        app_rows.push(b.row(sym, color, name, sub, None, Some(s)));
        if *id == "chrome" {
            let bt = b.button("Import…", act::CHROME_IMPORT);
            app_rows.push(b.row(
                "key.fill",
                NSColor::systemYellowColor(),
                "Import from Mac Chrome",
                "Your Mac Chrome logins, saved passwords, bookmarks and history, so you don't sign in again in Linux.",
                None,
                Some(view(&bt)),
            ));
        } else if *id == "t3code" {
            let bt = b.button("Import…", act::T3_IMPORT);
            app_rows.push(b.row(
                "slider.horizontal.3",
                NSColor::systemPurpleColor(),
                "Import from Mac T3",
                "Your T3 web app preferences: labs, threads, composer, sidebar, fonts.",
                None,
                Some(view(&bt)),
            ));
        }
    }
    let bt = b.button("Import", act::SSH_IMPORT);
    app_rows.push(b.row(
        "key.horizontal.fill",
        NSColor::systemGrayColor(),
        "SSH keys and config",
        "Links your Mac's ~/.ssh into Linux: same keys and hosts, always current. Optional.",
        None,
        Some(view(&bt)),
    ));
    let bt = b.button("Import…", act::GH_IMPORT);
    app_rows.push(b.row(
        "terminal.fill",
        NSColor::systemIndigoColor(),
        "GitHub CLI",
        "Installs gh in Linux with your Mac settings and github.com sign-in. Optional.",
        None,
        Some(view(&bt)),
    ));
    app_rows.push(b.row(
        "bag.fill",
        NSColor::systemBlueColor(),
        "Everything else",
        "Install from Software inside GNOME (Flathub and Fedora). No password needed. Turning an app off here does not uninstall it.",
        None,
        None,
    ));
    let apps = vec![view(&card(mtm, &app_rows))];

    // ----- Permissions -----
    let perm = [
        {
            let s = b.switch(act::CAMERA);
            b.row(
                "camera.fill",
                NSColor::systemGreenColor(),
                "Mac Camera",
                "Appears in Linux as \"Mac Camera\" while on. macOS asks once for permission.",
                None,
                Some(s),
            )
        },
        {
            let s = b.switch(act::MIC);
            b.row(
                "mic.fill",
                NSColor::systemRedColor(),
                "Mac Microphone",
                "Appears in Linux as \"Mac Microphone\" while on. OrbStack's own microphone records silence.",
                None,
                Some(s),
            )
        },
        b.row("speaker.wave.2.fill", NSColor::systemPinkColor(), "Sound", "Plays through the Mac's speakers out of the box.", None, None),
        b.row(
            "lock.open.fill",
            NSColor::systemGrayColor(),
            "No Linux Passwords",
            "Your Mac account is the security boundary: installing software or changing settings in Linux never asks for a password.",
            None,
            None,
        ),
    ];
    let permissions = vec![view(&card(mtm, &perm))];

    // ----- Sharing -----
    let files_bt = b.button("Show in Finder", act::FINDER);
    let share = [
        b.row(
            "house.fill",
            NSColor::systemTealColor(),
            "Mac Home in Linux",
            &format!("{} has the same path inside Linux, and is \"Mac Home\" in Files.", app::mac_home()),
            None,
            None,
        ),
        b.row("externaldrive.fill", NSColor::systemBlueColor(), "Linux Files on the Mac", "", Some(lbl::LINUX_FILES), Some(view(&files_bt))),
    ];
    let sharing = vec![view(&card(mtm, &share))];

    // ----- Network -----
    let net = [
        b.row("globe", NSColor::systemBlueColor(), "Hostname", "", Some(lbl::HOST), None),
        b.row("point.3.connected.trianglepath.dotted", NSColor::systemIndigoColor(), "Address", "", Some(lbl::IP), None),
        b.row(
            "wifi",
            NSColor::systemGreenColor(),
            "Online for Apps",
            "Linux uses the Mac's connection; apps always see it as online (NetworkManager is off).",
            None,
            None,
        ),
    ];
    let network = vec![view(&card(mtm, &net))];

    // ----- Machine -----
    let snapshots = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), NSRect::ZERO, false);
    size(&snapshots, Some(210.0), None);
    b.ui.snapshots = Some(snapshots.clone());
    let restore = b.button("Restore…", act::RESTORE);
    let take = b.button("Take", act::SNAPSHOT);
    let snap_controls = hstack(mtm, &[&snapshots, &restore, &take], 6.0);
    let start_stop = b.button("Start", act::START_STOP);
    let res_bt = b.button("Configure…", act::RESOURCES);
    let export = b.button("Export…", act::EXPORT);
    let repair = b.button("Repair", act::REPAIR);
    let close = b.button("Close GNOME", act::CLOSE);
    let delete = b.button("Delete…", act::DELETE);
    let mach = [
        b.row("cpu.fill", NSColor::systemPurpleColor(), "State", "", Some(lbl::MACHINE), Some(view(&hstack(mtm, &[&close, &start_stop], 6.0)))),
        b.row("slider.horizontal.3", NSColor::systemPinkColor(), "Resources", "", Some(lbl::RESOURCES), Some(view(&res_bt))),
        b.row("clock.arrow.circlepath", NSColor::systemOrangeColor(), "Snapshots", "", Some(lbl::SNAPSHOTS), Some(view(&snap_controls))),
        b.row(
            "archivebox.fill",
            NSColor::systemBrownColor(),
            "Backup",
            "A full copy of the machine to ~/gnomac backups (OrbStack can import it).",
            None,
            Some(view(&export)),
        ),
        b.row("wrench.and.screwdriver.fill", NSColor::systemGrayColor(), "Setup", "", Some(lbl::SETUP), Some(view(&repair))),
        b.row("trash.fill", NSColor::systemRedColor(), "Delete Machine", "Removes Linux and everything in it. Your Mac files stay.", None, Some(view(&delete))),
    ];
    let machine = vec![view(&card(mtm, &mach))];

    // ----- Startup -----
    let start = [
        {
            let s = b.switch(act::LOGIN);
            b.row(
                "person.crop.circle.fill",
                NSColor::systemBlueColor(),
                "Open Gnomac at Login",
                "Gnomac starts with your Mac (menu bar item and window).",
                None,
                Some(s),
            )
        },
        {
            let s = b.switch(act::LAUNCH_ON_OPEN);
            b.row("play.circle.fill", NSColor::systemGreenColor(), "Launch GNOME When Gnomac Opens", "Skip the Launch click.", None, Some(s))
        },
        {
            let s = b.switch(act::UPDATE_CHECK);
            b.row(
                "arrow.down.circle.fill",
                NSColor::systemTealColor(),
                "Check for New Versions",
                "Once a day Gnomac asks GitHub (api.github.com) for its latest release. Nothing about you or your Mac is sent.",
                None,
                Some(s),
            )
        },
        {
            let d = b.button("Download", act::DOWNLOAD);
            b.row("shippingbox.fill", NSColor::systemIndigoColor(), "Version", "", Some(lbl::NEW_VERSION), Some(view(&d)))
        },
        {
            let s = b.switch(act::AUTOSTART);
            b.row(
                "power",
                NSColor::systemGrayColor(),
                "GNOME Starts with the Machine",
                "GNOME comes back by itself after OrbStack or the Mac restarts.",
                None,
                Some(s),
            )
        },
    ];
    let startup = vec![view(&card(mtm, &start))];

    // ----- assemble: sidebar | content -----
    let content = NSView::new(mtm);
    content.setFrame(NSRect::new(NSPoint::new(SIDEBAR, 0.0), NSSize::new(W - SIDEBAR, H)));
    let page_title = label(mtm, "Home", 20.0, true, None);
    b.ui.page_title = Some(page_title.clone());
    for page in [home, apps, permissions, sharing, network, machine, startup] {
        let p = NSStackView::new(mtm);
        p.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        p.setAlignment(NSLayoutAttribute::Leading);
        p.setSpacing(14.0);
        p.setEdgeInsets(NSEdgeInsets { top: 90.0, left: 40.0, bottom: 20.0, right: 40.0 });
        p.setFrame(content.bounds());
        for v in &page {
            p.addView_inGravity(v, NSStackViewGravity::Top);
        }
        content.addSubview(&p);
        b.ui.pages.push(p);
    }
    let title_holder = hstack(mtm, &[&page_title], 0.0);
    title_holder.setFrame(NSRect::new(NSPoint::new(44.0, H - 70.0), NSSize::new(400.0, 40.0)));
    content.addSubview(&title_holder);

    let sidebar = NSVisualEffectView::new(mtm);
    sidebar.setMaterial(NSVisualEffectMaterial::Sidebar);
    sidebar.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    sidebar.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(SIDEBAR, H)));
    let side = NSStackView::new(mtm);
    side.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    side.setAlignment(NSLayoutAttribute::Leading);
    side.setSpacing(6.0);
    side.setEdgeInsets(NSEdgeInsets { top: 60.0, left: 16.0, bottom: 20.0, right: 16.0 });
    side.setFrame(sidebar.bounds());
    for (i, (name, sym, color)) in PAGES.iter().enumerate() {
        let t = tile(mtm, sym, &color(), 26.0);
        let l = label(mtm, name, 14.0, false, None);
        let row = hstack(mtm, &[&t, &l], 10.0);
        row.setEdgeInsets(NSEdgeInsets { top: 5.0, left: 8.0, bottom: 5.0, right: 8.0 });
        size(&row, Some(SIDEBAR - 32.0), None);
        let item = row;
        let g = unsafe { NSClickGestureRecognizer::initWithTarget_action(mtm.alloc(), Some(target), Some(sel!(page:))) };
        item.addGestureRecognizer(&g);
        side.addView_inGravity(&item, NSStackViewGravity::Top);
        if i == 0 {
            side.setCustomSpacing_afterView(16.0, &item); // Home stands apart, as in Settings apps
        }
        b.ui.sidebar.push((item, l));
    }
    let version = label(mtm, &format!("Version {}", env!("CARGO_PKG_VERSION")), 12.0, false, Some(NSColor::secondaryLabelColor()));
    let log_bt = b.button("Show Log…", act::LOG);
    log_bt.setBordered(false);
    log_bt.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    let footer = vstack(mtm, &[&version, &log_bt], 2.0);
    footer.setEdgeInsets(NSEdgeInsets { top: 0.0, left: 12.0, bottom: 0.0, right: 0.0 });
    side.addView_inGravity(&footer, NSStackViewGravity::Bottom);
    sidebar.addSubview(&side);

    let root = NSView::new(mtm);
    root.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(W, H)));
    root.addSubview(&sidebar);
    root.addSubview(&content);
    window.setContentView(Some(&root));
    b.ui.window = Some(window.clone());

    // ----- menu-bar item -----
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    let mut item = |title: &str, tag: isize, key: &str| {
        let it = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(title), Some(sel!(menuAct:)), &ns(key)) };
        unsafe { it.setTarget(Some(target)) };
        it.setTag(tag);
        b.ui.menu.push((tag, it.clone()));
        menu.addItem(&it);
        it
    };
    item("Launch GNOME", act::LAUNCH, "");
    let fs = item("Full Screen", act::FULLSCREEN, "f");
    fs.setKeyEquivalentModifierMask(NSEventModifierFlags::Control | NSEventModifierFlags::Option | NSEventModifierFlags::Command);
    hotkey::register(target.retain(), fs);
    item("Close GNOME", act::CLOSE, "");
    item("Update System", act::UPDATE, "");
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    item("Mac Camera in Linux", act::CAMERA, "");
    item("Mac Microphone in Linux", act::MIC, "");
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    item("Show Gnomac", act::SHOW_WINDOW, "");
    menu.addItem(&*unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns("Quit Gnomac"), Some(sel!(terminate:)), &ns("q")) });
    let status_item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(sb) = status_item.button(mtm) {
        match symbol("macwindow.on.rectangle", 14.0) {
            Some(img) => {
                img.setTemplate(true);
                sb.setImage(Some(&img));
            }
            None => sb.setTitle(&ns("Gnomac")),
        }
    }
    status_item.setMenu(Some(&menu));

    // ----- app menu: Close Window (⌘W), Quit (⌘Q) -----
    let main_menu = NSMenu::new(mtm);
    let app_item = NSMenuItem::new(mtm);
    let app_menu = NSMenu::new(mtm);
    for (t, s, k) in [("Close Window", sel!(performClose:), "w"), ("Quit Gnomac", sel!(terminate:), "q")] {
        app_menu.addItem(&*unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(t), Some(s), &ns(k)) });
    }
    app_item.setSubmenu(Some(&app_menu));
    main_menu.addItem(&app_item);
    ns_app.setMainMenu(Some(&main_menu));

    *ctrl.ivars().borrow_mut() = b.ui;
    // GNOMAC_PAGE=n opens on page n (docs screenshots)
    ctrl.show_page(std::env::var("GNOMAC_PAGE").ok().and_then(|p| p.parse().ok()).filter(|p| *p < PAGES.len()).unwrap_or(0));
    ns_app.setDelegate(Some(ProtocolObject::from_ref(&*ctrl)));
    let _timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(0.5, target, sel!(tick:), None, true) };
    poller();
    window.center();
    ctrl.redraw();
    ctrl.show();
    if c.launch_on_open && orb::detect_orb().is_some() {
        work("Launching GNOME", || setup_then(true));
    }
    let _keep = (status_item, ctrl);
    ns_app.run();
}

/// Control-Option-Command-F from anywhere, GNOME's window included. A Carbon hot key is delivered only to the app
/// that registered it and needs no permission (no event tap).
mod hotkey {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::NSMenuItem;
    use std::cell::RefCell;
    use std::ffi::c_void;

    #[repr(C)]
    struct EventTypeSpec(u32, u32);
    #[repr(C)]
    struct HotKeyId(u32, u32);
    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn GetApplicationEventTarget() -> *mut c_void;
        fn InstallEventHandler(
            t: *mut c_void,
            h: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32,
            n: u32,
            l: *const EventTypeSpec,
            ud: *mut c_void,
            out: *mut *mut c_void,
        ) -> i32;
        fn RegisterEventHotKey(code: u32, mods: u32, id: HotKeyId, t: *mut c_void, opts: u32, out: *mut *mut c_void) -> i32;
    }
    thread_local!(static ITEM: RefCell<Option<(Retained<AnyObject>, Retained<NSMenuItem>)>> = const { RefCell::new(None) });

    extern "C" fn pressed(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> i32 {
        ITEM.with(|i| {
            if let Some((t, it)) = &*i.borrow()
                && it.isEnabled()
            {
                let _: () = unsafe { msg_send![&**t, menuAct: &**it] };
            }
        });
        0
    }

    pub fn register(target: Retained<AnyObject>, item: Retained<NSMenuItem>) {
        ITEM.with(|i| *i.borrow_mut() = Some((target, item)));
        const KEYB: u32 = u32::from_be_bytes(*b"keyb"); // kEventClassKeyboard
        const PRESSED: u32 = 5; // kEventHotKeyPressed
        const KEY_F: u32 = 3; // kVK_ANSI_F
        const MODS: u32 = 0x100 | 0x800 | 0x1000; // cmdKey | optionKey | controlKey
        let mut h = std::ptr::null_mut();
        unsafe {
            let t = GetApplicationEventTarget();
            InstallEventHandler(t, pressed, 1, &EventTypeSpec(KEYB, PRESSED), std::ptr::null_mut(), &mut h);
            if RegisterEventHotKey(KEY_F, MODS, HotKeyId(u32::from_be_bytes(*b"gnmc"), 1), t, 0, &mut h) != 0 {
                eprintln!("gnomac: Control-Option-Command-F is taken by another app; use the menu instead");
            }
        }
    }
}
