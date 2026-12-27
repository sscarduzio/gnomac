//! The app window (sidebar + pages of cards, in the style of macOS settings apps) and the menu-bar item.
//! objc2 + AppKit, no UI toolkit. Work runs on background threads that write into `SHARED`; a 0.5 s timer on
//! the main thread redraws from it, and a poller refreshes the status every 3 s.
use crate::app::{self, Config, Status};
use crate::bridge::Kind;
use crate::orb::{self, Detect, Resources};
use crate::provision::{self, AGENTS, EXTRAS};
use crate::{ax, keys};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::time::Duration;

mod actions;
mod hotkey;
mod pages;
mod text;
pub use pages::run;
use pages::*;

// ---------- shared state between worker threads and the UI ----------

struct Shared {
    /// a newer Gnomac release (from the daily check)
    update: Option<String>,
    status: Option<Status>,
    busy: Option<String>,
    progress: Option<f64>,
    message: String,
    /// the row (act tag) the message is about, on the Apps and Import pages. 0: none
    row: isize,
    /// what the Apps page is to change: an app, and whether it shall be in Linux. Nothing happens until the click
    marks: Vec<(&'static str, bool)>,
    /// the apps of the last click, but for those done
    apps: Vec<(&'static str, AppState)>,
}

impl Shared {
    /// Forget marks for what is so already: done by the last click, or inside Linux meanwhile. Undone there later, it
    /// must not come back as something to do.
    fn settle(&mut self) {
        if let Some(r) = self.status.as_ref().and_then(|st| st.setup.as_ref()).filter(|r| r.installed) {
            self.marks.retain(|(id, want)| r.extras.contains(id) != *want);
        }
    }
}

#[derive(Clone, PartialEq)]
enum AppState {
    Waiting,
    /// being installed or removed
    Working,
    Failed(String),
}

static SHARED: Mutex<Shared> =
    Mutex::new(Shared { update: None, status: None, busy: None, progress: None, message: String::new(), row: 0, marks: vec![], apps: vec![] });
static REFRESH: AtomicBool = AtomicBool::new(true);
/// Someone can see Gnomac's window, or part of it (Controller::look): the poller refreshes every 3 s then, else every 30 s.
static VISIBLE: AtomicBool = AtomicBool::new(true);
/// Machines whose owner was asked this run whether to bring an older setup up to date (Repair stays available).
static UPGRADE_ASKED: Mutex<Vec<String>> = Mutex::new(vec![]);
/// Set once Full Disk Access shows up after the guided flow: the tick reopens that import.
static ACCESS_READY: AtomicIsize = AtomicIsize::new(0); // the import (act tag) to reopen

fn shared<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    f(&mut SHARED.lock().unwrap_or_else(|e| e.into_inner()))
}

fn cfg() -> Config {
    Config::load() // always from disk: `gnomac set` in a terminal changes it too
}

/// The last status, unless it is about another machine (the desktop was switched since).
fn current(c: &Config) -> Option<Status> {
    shared(|s| s.status.clone()).filter(|s| s.about == c.machine())
}

fn is_busy() -> bool {
    shared(|s| s.busy.is_some())
}

use app::log;

/// The clipboard, without waiting for the timer. On the main thread.
fn clip_now(front: bool) {
    let c = cfg();
    let st = current(&c).unwrap_or_default();
    crate::clip::tick(&c, st.open(), is_busy() || st.locked, front, log);
}

/// Linux copied something (clip::WAKE), on the reader's thread: the pasteboard is written on the main one.
fn clip_arrived() {
    unsafe extern "C" {
        static _dispatch_main_q: std::ffi::c_void;
        fn dispatch_async_f(queue: *const std::ffi::c_void, context: *mut std::ffi::c_void, work: extern "C" fn(*mut std::ffi::c_void));
    }
    extern "C" fn work(_: *mut std::ffi::c_void) {
        clip_now(ax::linux_front());
    }
    unsafe { dispatch_async_f(&raw const _dispatch_main_q, std::ptr::null_mut(), work) }
}

/// Run `f` on a worker thread, showing `what` meanwhile; one operation at a time.
fn work(what: &str, f: impl FnOnce() -> Result<String, String> + Send + 'static) {
    work_in(0, what, f);
}

/// The same for a row of the Apps or Import page, which shows how it goes and how it went.
fn work_in(row: isize, what: &str, f: impl FnOnce() -> Result<String, String> + Send + 'static) {
    let started = shared(|s| {
        if let Some(b) = &s.busy {
            s.message = format!("Still busy: {b}. Try again when it finishes."); // the click is dropped, say why
            return false;
        }
        s.busy = Some(what.to_string());
        s.message = format!("{what}…");
        s.row = row;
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
            let _ = Kind::ALL.map(crate::bridge::state); // for the window
            if ticks % 8 == 0 {
                crate::bridge::watch_lan();
            }
            // 3 s while someone looks or something is changing, 30 s otherwise: each poll runs several orbctl
            // processes (and a shell in the machine).
            let busy = is_busy();
            let moving = shared(|s| s.status.as_ref().and_then(|p| p.machine.as_ref()).is_some_and(|m| m.state != "running" && m.state != "stopped"));
            let every = if VISIBLE.load(Ordering::SeqCst) || busy || moving { 12 } else { 120 };
            if REFRESH.swap(false, Ordering::SeqCst) || ticks >= every {
                ticks = 0;
                let c = cfg();
                let prev = current(&c);
                let update = if c.update_check { app::available_update() } else { None }; // cached: one request a day
                shared(|s| s.update = update);
                let mut st = app::status(&c, !busy); // takes seconds
                let c = cfg();
                if st.about != c.machine() {
                    REFRESH.store(true, Ordering::SeqCst); // the desktop was switched meanwhile
                    continue;
                }
                if let Some(p) = prev.filter(|p| st.running() && p.about == st.about) {
                    st.window = st.window.or(p.window);
                }
                if !st.unknown() {
                    app::reconcile_bridges(&c, st.running(), st.open(), is_busy() || st.locked); // what the saved setting (GUI or CLI) says
                }
                shared(|s| {
                    if busy || st.locked {
                        // not probed while an action runs; what it did meanwhile stands
                        st.setup = s.status.take().filter(|p| st.running() && p.about == st.about).and_then(|p| p.setup);
                    }
                    s.status = Some(st);
                    s.settle();
                });
            }
            ticks += 1;
            std::thread::sleep(Duration::from_millis(250));
        }
    });
}

/// Setup with progress shown in the hero card. Returns whether an open desktop must reopen, and what to tell the user.
fn set_up(o: &orb::Orb, c: &Config) -> Result<(bool, String), String> {
    let done = app::setup(o, c, &mut |ev| match ev {
        provision::Event::Step { index, total, title, skipped } => {
            let p = (index as f64 + if skipped { 1.0 } else { 0.0 }) / total as f64;
            shared(|s| {
                s.progress = Some(p);
                s.message = format!("Setting up, step {} of {total}: {title}{}", index + 1, if skipped { "" } else { "…" });
            });
            log(&format!("step {}/{total} {title} skipped={skipped}", index + 1));
        }
        provision::Event::Line(l) => log(l),
        provision::Event::App(..) => {}
    })?;
    shared(|s| {
        s.progress = None;
        for (id, r) in &done.failed {
            // still marked: a click on Install tries them again
            s.marks.push((id, true));
            s.apps.push((id, AppState::Failed(r.clone().err().unwrap_or_default())));
        }
    });
    Ok((done.reopen, done.warnings.iter().map(|w| format!("⚠️ {w}")).collect::<Vec<_>>().join(" ")))
}

/// Open the desktop, first setting it up if it never was, or if its viewer must be rebuilt. Steps that are only out of
/// date (a newer Gnomac) wait for the user's yes: see offer_setup_upgrade.
fn launch() -> Result<String, String> {
    let (o, c) = (orb::require()?, cfg());
    let mut note = String::new();
    let ready = match o.machine(c.machine())? {
        None => false,
        Some(m) => {
            if !m.running() {
                o.run(&["start", c.machine()])?;
            }
            let r = provision::recorded(&o, c.machine(), c.desktop, &c.extras, orb::SLOW)?;
            r.installed && !r.viewer_stale
        }
    };
    if !ready {
        note = set_up(&o, &c)?.1;
    }
    shared(|s| s.message = format!("Opening {}…", c.desktop.name()));
    let reopen = app::open_window(&o, &c)?;
    Ok(if reopen.is_empty() { note } else { reopen })
}

fn repair() -> Result<String, String> {
    let (_, note) = set_up(&orb::require()?, &cfg())?;
    Ok(if note.is_empty() { "Setup complete.".into() } else { note })
}

/// Is this day ("MMDD") one of those with the Christmas logo?
fn christmas(day: &str) -> bool {
    ("1220"..="1227").contains(&day)
}

/// Another logo than the one shown (Christmas's or not)? Unknown days change nothing.
fn logo_change(shown: bool, day: &str) -> Option<bool> {
    (!day.is_empty() && christmas(day) != shown).then_some(!shown)
}

/// The Dock's icon while the app runs, and Home's picture. Gnomac may run for weeks: `tick` looks again now and then.
fn show_logo(mtm: MainThreadMarker, picture: Option<&NSImageView>) {
    static CHRISTMAS: AtomicBool = AtomicBool::new(false);
    let ns_app = NSApplication::sharedApplication(mtm);
    if let Some(on) = logo_change(CHRISTMAS.load(Ordering::SeqCst), &today()) {
        CHRISTMAS.store(on, Ordering::SeqCst);
        let png = on.then(|| NSData::with_bytes(include_bytes!("../../assets/logo-christmas.png")));
        let image = png.and_then(|p| NSImage::initWithData(objc2::AnyThread::alloc(), &p));
        unsafe { ns_app.setApplicationIconImage(image.as_deref()) }; // None: the app's own
    }
    if let (Some(p), Some(i)) = (picture, ns_app.applicationIconImage()) {
        p.setImage(Some(&i.copy())); // AppKit changes its image in place: the view would not notice
    }
}

/// The Mac's date as "MMDD" (GNOMAC_DAY: for tests and screenshots).
fn today() -> String {
    let date = || std::process::Command::new("/bin/date").arg("+%m%d").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    std::env::var("GNOMAC_DAY").ok().or_else(|| date().ok()).unwrap_or_default()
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
    pub const PASSKEY: isize = 14;
    pub const LOGIN: isize = 19;
    pub const RESOURCES: isize = 21;
    pub const REPAIR: isize = 22;
    pub const FULLSCREEN: isize = 24;
    pub const UPDATE: isize = 25;
    pub const CHROME_IMPORT: isize = 27;
    pub const T3_IMPORT: isize = 28;
    pub const SSH_IMPORT: isize = 29;
    pub const GH_IMPORT: isize = 30;
    pub const DOWNLOAD: isize = 32;
    pub const DESKTOP: isize = 33;
    pub const INSTALL: isize = 34; // and remove: what is marked
    pub const UNDO: isize = 35;
    pub const SHOW_WINDOW: isize = 23;
    pub const PREF: isize = 40; // + index into app::PREFS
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
    pub const CAMERA: isize = 13;
    pub const MIC: isize = 14;
    pub const CLIPBOARD: isize = 15;
    pub const APPS: isize = 16;
    pub const IMPORT: isize = 17;
    pub const PASSKEY: isize = 18;
    pub const LAN: isize = 19;
    pub const AGENTS: isize = 20;
    pub const DARK: isize = 21;
    pub const DONE: isize = 1000; // + act tag: what stands before a row's button
}

/// (title, SF Symbol, tile color)
type Page = (&'static str, &'static str, fn() -> Retained<NSColor>);
const PAGES: &[Page] = &[
    ("Home", "house.fill", NSColor::systemBlueColor),
    ("Apps", "square.grid.2x2.fill", NSColor::systemOrangeColor),
    ("Import", "square.and.arrow.down.fill", NSColor::systemIndigoColor),
    ("Permissions", "hand.raised.fill", NSColor::systemBlueColor),
    ("Sharing", "folder.fill", NSColor::systemTealColor),
    ("Network", "network", NSColor::systemBlueColor),
    ("Machine", "cpu.fill", NSColor::systemPurpleColor),
    ("Startup", "power", NSColor::systemGrayColor),
];

const W: f64 = 960.0;
const H: f64 = 710.0;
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
    /// for each app: its box, and how it stands
    boxes: Vec<(isize, Retained<NSButton>, Retained<NSTextField>)>,
    /// turning while their row's work runs, in place of its button
    spinners: Vec<(isize, Retained<NSProgressIndicator>)>,
    menu: Vec<(isize, Retained<NSMenuItem>)>,
    launch: Option<Retained<NSButton>>,
    /// the symbol on it: a new picture lays the whole window out again, so only when it changes
    launch_icon: std::cell::Cell<&'static str>,
    logo: Option<Retained<NSImageView>>,
    linux_windows: RefCell<Vec<i64>>,
    bar: Option<Retained<NSProgressIndicator>>,
    snapshots: Option<Retained<NSPopUpButton>>,
    desktop: Option<Retained<NSPopUpButton>>,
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
            self.look();
            let c = cfg();
            let st = current(&c).unwrap_or_default();
            let busy = is_busy() || st.locked;
            keys::tap::tick(&c, busy, log);
            hotkey::lock_key(ax::linux_front(), log);
            crate::clip::tick(&c, st.open(), busy, ax::linux_front(), log);
            let ask = ACCESS_READY.load(Ordering::SeqCst) != 0 || actions::older_setup(&c, &st).is_some();
            self.draw(c, st);
            static TICKS: AtomicU32 = AtomicU32::new(0);
            let ticks = TICKS.fetch_add(1, Ordering::SeqCst);
            if !VISIBLE.load(Ordering::SeqCst) && ticks.is_multiple_of(8) {
                let (now, ui) = (ax::linux_windows(), self.ivars().borrow());
                if ui.linux_windows.replace(now.clone()) != now {
                    REFRESH.store(true, Ordering::SeqCst); // perhaps the desktop, opened or closed from Linux
                }
            }
            if ticks % 1200 == 1199 {
                show_logo(self.mtm(), self.ivars().borrow().logo.as_deref()); // every 10 minutes
            }
            if ask && NSApplication::sharedApplication(self.mtm()).modalWindow().is_none() {
                // not from here: the timer waits for its callback, and with it keys, clipboard and window would freeze
                unsafe { self.performSelector_withObject_afterDelay(sel!(prompts), None, 0.0) };
            }
        }

        /// Another app came to the front. A Linux window: what was copied on the Mac must be there before the user pastes.
        #[unsafe(method(activated:))]
        fn activated(&self, n: &NSNotification) {
            let app = n.userInfo().and_then(|i| i.objectForKey(unsafe { NSWorkspaceApplicationKey })).and_then(|a| a.downcast::<NSRunningApplication>().ok());
            let linux = app.is_some_and(|a| ax::is_linux_apps(&a));
            hotkey::lock_key(linux, log);
            if linux {
                clip_now(true); // by the notification: NSWorkspace may still name the app before
            }
        }

        /// The window was covered or uncovered.
        #[unsafe(method(uncovered:))]
        fn uncovered(&self, _n: &NSNotification) {
            if self.look() {
                self.redraw();
            }
        }

        /// Whatever asks the user something by itself.
        #[unsafe(method(prompts))]
        fn prompts(&self) {
            let tag = ACCESS_READY.swap(0, Ordering::SeqCst);
            if tag != 0 {
                self.show();
                self.handle(tag);
            }
            self.offer_setup_upgrade();
        }
    }

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSApplicationDelegate for Controller {
        /// gnomac://settings[/page], gnomac://fullscreen, gnomac://update (opened from Linux with `mac open`).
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
                        if confirm(MainThreadMarker::from(self), "Update the Linux system?", "Gnomac takes a snapshot, then updates the Linux system and its apps.", "Update") {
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

/// The answer to every question while a picture is drawn (`pages::picture`), which opens no window.
static ANSWER: Mutex<Option<bool>> = Mutex::new(None);

fn confirm(mtm: MainThreadMarker, title: &str, text: &str, ok: &str) -> bool {
    if let Some(yes) = *ANSWER.lock().unwrap() {
        println!("? {title} {text} [{ok}] {}", if yes { "yes" } else { "no" });
        return yes;
    }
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
    if let Some(app) = app::bundle_path() {
        app::open([std::ffi::OsStr::new("-R"), app.as_os_str()]);
    }
    app::open(["x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles"]);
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

/// The switch tag of a setting in app::PREFS.
fn pref(key: &str) -> isize {
    act::PREF + app::PREFS.iter().position(|p| p.key == key).expect("pref") as isize
}

const CPU: &[u64] = &[0, 2, 4, 6, 8];
const MEM_GB: &[u64] = &[0, 4, 8, 12, 16];
const DISK_GB: &[u64] = &[0, 64, 128, 256];

#[cfg(test)]
mod tests {
    #[test]
    fn the_christmas_logo_has_its_week() {
        assert!(!super::christmas("1219") && super::christmas("1220") && super::christmas("1227") && !super::christmas("1228"));
        assert!(!super::christmas("0120") && !super::christmas(""));
        assert!(super::today().len() == 4);
        // it comes and goes while Gnomac runs
        let change = |shown, day| super::logo_change(shown, day);
        assert_eq!((change(false, "1219"), change(false, "1220"), change(true, "1227"), change(true, "1228")), (None, Some(true), None, Some(false)));
        assert_eq!((change(true, ""), change(false, "")), (None, None));
    }
}
