//! The app window (sidebar + pages of cards, in the style of macOS settings apps) and the menu-bar item.
//! objc2 + AppKit, no UI toolkit. Work runs on background threads that write into `SHARED`; a 0.5 s timer on
//! the main thread redraws from it, and a poller refreshes the status every 3 s.
use crate::app::{self, Config, Status};
use crate::provision::{self, AGENTS, EXTRAS};
use crate::vm::{self, Machine, Resources, Vm};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod actions;
mod pages;
mod text;
pub use pages::run;
use pages::*;

// ---------- shared state between worker threads and the UI ----------

/// What belongs to the Mac, not to one machine; and what is known of each.
struct Shared {
    /// a newer Gnomac release (from the daily check)
    update: Option<String>,
    /// The Mac's keyboard layout name, e.g. "Finnish"
    mac_layout: Option<String>,
    login_item: bool,
    /// all machines, or why they can't be listed. None: nobody has looked yet
    all: Option<Result<Vec<Machine>, String>>,
    /// the machine whose pages are shown. None: the list of all
    at: Option<String>,
    /// what the list says that is about none of its machines
    note: String,
    sides: Vec<Side>,
}

/// How it stands with one machine: each has its own work, and says how that goes.
#[derive(Default)]
struct Side {
    machine: String,
    status: Option<Status>,
    busy: Option<String>,
    progress: Option<f64>,
    /// it is being made, and the user may stop that
    cancel: bool,
    /// the user did
    stop: Arc<AtomicBool>,
    message: String,
    /// the row (act tag) the message is about, on the Apps and Import pages. 0: none
    row: isize,
    /// what the Apps page is to change: an app, and whether it shall be in Linux. Nothing happens until the click
    marks: Vec<(&'static str, bool)>,
    /// the apps of the last click, but for those done
    apps: Vec<(&'static str, AppState)>,
}

impl Side {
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
    Mutex::new(Shared { update: None, mac_layout: None, login_item: false, all: None, at: None, note: String::new(), sides: vec![] });
static REFRESH: AtomicBool = AtomicBool::new(true);
/// Someone can see Gnomac's window, or part of it (Controller::look): the poller refreshes every 3 s then, else every 30 s.
static VISIBLE: AtomicBool = AtomicBool::new(true);
/// Machines whose owner was asked this run whether to bring an older setup up to date (Repair stays available).
static UPGRADE_ASKED: Mutex<Vec<String>> = Mutex::new(vec![]);
/// Set once macOS lets us read Chrome's folder: the tick reopens that import (its act tag) for that machine.
static ACCESS_READY: Mutex<Option<(String, isize)>> = Mutex::new(None);

fn shared<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    f(&mut SHARED.lock().unwrap_or_else(|e| e.into_inner()))
}

fn side<R>(machine: &str, f: impl FnOnce(&mut Side) -> R) -> R {
    shared(|s| {
        let i = s.sides.iter().position(|x| x.machine == machine).unwrap_or_else(|| {
            s.sides.push(Side { machine: machine.into(), ..Default::default() });
            s.sides.len() - 1
        });
        f(&mut s.sides[i])
    })
}

/// All machines, as last seen.
fn all() -> Vec<Machine> {
    shared(|s| s.all.clone()).and_then(Result::ok).unwrap_or_default()
}

/// The settings of the machine whose pages are shown, else of the one used last. Always from disk: `gnomac set` in a terminal
/// changes them too.
fn cfg() -> Config {
    shared(|s| s.at.clone()).map_or_else(Config::load, |m| Config::of(&m))
}

fn status_of(machine: &str) -> Status {
    side(machine, |s| s.status.clone()).unwrap_or_default()
}

fn is_busy(machine: &str) -> bool {
    side(machine, |s| s.busy.is_some())
}

use app::log;

/// Run `f` on a worker thread, showing `what` meanwhile; one operation at a time for each machine.
fn work(machine: &str, what: &str, f: impl FnOnce() -> Result<String, String> + Send + 'static) {
    work_in(machine, 0, what, f);
}

/// The same for a row of the Apps or Import page, which shows how it goes and how it went.
fn work_in(machine: &str, row: isize, what: &str, f: impl FnOnce() -> Result<String, String> + Send + 'static) {
    let machine = machine.to_string();
    let started = side(&machine, |s| {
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
    log(&format!("== {what} ({machine})"));
    std::thread::spawn(move || {
        // a panic must not leave the app busy forever
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err("internal error (details in the log)".into()));
        log(&format!("== result: {r:?}"));
        let text =
            r.unwrap_or_else(|e| if e == crate::first::CANCELLED { "Cancelled. Nothing was kept.".into() } else { format!("⚠️ {}", actions::upper(&e)) });
        // deleted, or given up before it was made: the list says what there is to say, in place of the machine
        if vm::files().saved(&machine) == Ok(None) {
            shared(|s| {
                s.sides.retain(|x| x.machine != machine);
                s.note = text;
            });
        } else {
            side(&machine, |s| {
                s.busy = None;
                s.progress = None;
                s.cancel = false;
                s.message = text;
            });
        }
        REFRESH.store(true, Ordering::SeqCst);
    });
}

fn poller() {
    std::thread::spawn(|| {
        let mut ticks = 0;
        loop {
            // 3 s while someone looks or something is changing, 30 s otherwise: each poll runs a shell in
            // the machine.
            let busy = shared(|s| s.sides.iter().any(|x| x.busy.is_some()));
            let every = if VISIBLE.load(Ordering::SeqCst) || busy { 12 } else { 120 };
            if REFRESH.swap(false, Ordering::SeqCst) || ticks >= every {
                ticks = 0;
                let c = cfg();
                let update = if c.update_check { app::available_update() } else { None }; // cached: one request a day
                let (layout, login) = (crate::keyboard::current().map(|k| k.0), app::login_item());
                shared(|s| (s.update, s.mac_layout, s.login_item) = (update, layout, login));
                // the one that is shown, the one the menu is about, and all that run; one that doesn't answer holds up no other
                let mut look: Vec<String> = vm::files().machines().unwrap_or_default().into_iter().filter(Machine::running).map(|m| m.name).collect();
                look.extend([c.machine, Config::load().machine]);
                look.sort();
                look.dedup();
                std::thread::scope(|s| look.iter().for_each(|m| drop(s.spawn(|| look_at(m)))));
            }
            ticks += 1;
            std::thread::sleep(Duration::from_millis(250));
        }
    });
}

/// Refresh what is known of one machine.
fn look_at(machine: &str) {
    let busy = is_busy(machine);
    let mut st = app::status(&Config::of(machine), !busy); // takes seconds
    if !st.unknown() {
        app::reconcile_passkeys(&Config::of(machine), st.running(), is_busy(machine) || st.locked); // what the saved setting (GUI or CLI) says
    }
    if let (true, Some(o)) = (st.running(), st.vm()) {
        crate::bridge::answer(&o, machine);
    }
    side(machine, |s| {
        if busy || st.locked {
            // not probed while an action runs; what it did meanwhile stands
            st.setup = s.status.take().filter(|_| st.running()).and_then(|p| p.setup);
        }
        s.status = Some(st);
        s.settle();
    });
}

/// Setup with progress shown in the list and in the hero card. Returns whether an open desktop must reopen, and what to tell the user.
fn set_up(o: &Vm, c: &Config) -> Result<(bool, String), String> {
    let m = &c.machine;
    let stop = Arc::new(AtomicBool::new(false));
    side(m, |s| s.stop = stop.clone());
    let done = app::setup(o, c, &stop, &mut |ev| match ev {
        provision::Event::Step { index, total, title, skipped } => {
            let p = (index as f64 + if skipped { 1.0 } else { 0.0 }) / total as f64;
            side(m, |s| {
                s.progress = Some(p);
                s.cancel = false;
                s.message = format!("Setting up, step {} of {total}: {title}{}", index + 1, if skipped { "" } else { "…" });
            });
            log(&format!("step {}/{total} {title} skipped={skipped}", index + 1));
        }
        provision::Event::Making(l) => {
            log(l);
            side(m, |s| {
                s.progress = percent(l).or(Some(0.0));
                s.cancel = !l.starts_with("Starting"); // from then on it is a machine, which stays
                s.message = format!("{l}…");
            });
        }
        provision::Event::Percent(p) => side(m, |s| s.message = format!("{} {p}%", s.message.trim_end_matches(|c: char| c != '…'))),
        provision::Event::Line(l) => log(l),
        provision::Event::App(..) => {}
    })?;
    side(m, |s| {
        s.progress = None;
        for (id, r) in &done.failed {
            // still marked: a click on Install tries them again
            s.marks.push((id, true));
            s.apps.push((id, AppState::Failed(r.clone().err().unwrap_or_default())));
        }
    });
    Ok((done.reopen, done.warnings.iter().map(|w| format!("⚠️ {w}")).collect::<Vec<_>>().join(" ")))
}

/// "Downloading Fedora 45: 35%" is 0.35.
fn percent(line: &str) -> Option<f64> {
    line.strip_suffix('%')?.rsplit(' ').next()?.parse::<f64>().ok().map(|p| p / 100.0)
}

/// Open the desktop, first setting it up if it never was. Steps that are only out of
/// date (a newer Gnomac) wait for the user's yes: see offer_setup_upgrade.
fn launch(machine: &str) -> Result<String, String> {
    let (o, c) = (vm::require()?, Config::of(machine));
    let mut note = String::new();
    let ready = match o.machine(machine)? {
        None => false,
        Some(m) => {
            if !m.running() {
                app::show_soon(&o, machine);
                app::boot(&o, &c)?;
            }
            provision::recorded(&o, machine, c.desktop, &c.extras, vm::SLOW)?.installed
        }
    };
    if !ready {
        note = set_up(&o, &c)?.1;
    }
    side(machine, |s| s.message = format!("Opening {}…", c.name));
    app::open_window(&o, &c)?;
    Ok(note)
}

fn repair(machine: &str) -> Result<String, String> {
    let (_, note) = set_up(&vm::require()?, &Config::of(machine))?;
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
    pub const DELETE: isize = 5;
    pub const FINDER: isize = 6;
    pub const LOG: isize = 7;
    pub const SNAPSHOT: isize = 9;
    pub const RESTORE: isize = 10;
    pub const CANCEL: isize = 11;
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
    pub const NEW: isize = 33;
    pub const INSTALL: isize = 34; // and remove: what is marked
    pub const UNDO: isize = 35;
    pub const SHOW_WINDOW: isize = 23;
    pub const ENTER: isize = 36;
    pub const BACK: isize = 37;
    pub const RENAME: isize = 38;
    pub const PRIVACY: isize = 39;
    pub const PREF: isize = 40; // + index into app::PREFS
    pub const EXTRA: isize = 100; // + index into EXTRAS
    /// In the list: + 10 * the row + what to do with its machine
    pub const ROW: isize = 1000;
    pub const IN_ROW: [isize; 6] = [LAUNCH, ENTER, RENAME, CLOSE, DELETE, CANCEL];
    /// In the menu-bar item: + the machine's place in Ui::items
    pub const ITEM: isize = 5000;
}

mod lbl {
    pub const STATUS: isize = 1;
    pub const DETAIL: isize = 2;
    pub const KEYBOARD: isize = 3;
    pub const RESOURCES: isize = 4;
    pub const MACHINE: isize = 5;
    pub const SNAPSHOTS: isize = 6;
    pub const SETUP: isize = 7;
    pub const NEW_VERSION: isize = 12;
    pub const APPS: isize = 16;
    pub const IMPORT: isize = 17;
    pub const PASSKEY: isize = 18;
    pub const AGENTS: isize = 20;
    pub const DARK: isize = 21;
    pub const NAME: isize = 22; // on Home and in the sidebar
    pub const FOLDER: isize = 23;
    pub const DELETE: isize = 24;
    pub const SHORTCUTS: isize = 25;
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
    ("System", "cpu.fill", NSColor::systemPurpleColor),
    ("Machines", "macwindow.on.rectangle", NSColor::systemBlueColor),
    ("General", "gearshape.fill", NSColor::systemGrayColor),
];
/// The first page that is about no machine: from here on it is the window's outer level.
const MACHINES: usize = 7;
const GENERAL: usize = 8;
const IMPORT: usize = 2;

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
    /// the sidebar inside a machine, and the outer one
    levels: Vec<Retained<NSStackView>>,
    /// the list of machines, and what is in it now
    list: Option<Retained<NSStackView>>,
    rows: Vec<Row>,
    /// what else the list says, below it
    list_note: Option<Retained<NSTextField>>,
    /// the machines in the menu
    items: Vec<(String, Retained<NSMenuItem>)>,
    status_menu: Option<Retained<NSMenu>>,
    new: Option<NewSheet>,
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
    bar: Option<Retained<NSProgressIndicator>>,
    snapshots: Option<Retained<NSPopUpButton>>,
}

/// A machine in the list. What changes all the time is set in place, the rest builds the list anew.
struct Row {
    shows: Shows,
    text: Retained<NSTextField>,
    bar: Option<Retained<NSProgressIndicator>>,
}

/// What a row is built from.
#[derive(Clone, PartialEq)]
struct Shows {
    machine: String,
    name: String,
    desktop: provision::Desktop,
    dot: text::Dot,
    /// its first button: title, act tag, whether it can be used
    button: (&'static str, isize, bool),
    /// Shut Down, Delete
    can: [bool; 2],
    bar: bool,
}

/// The question for a new machine while it is open: the name follows the desktop until the user types one.
struct NewSheet {
    names: Vec<String>,
    field: Retained<NSTextField>,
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

        /// The menu-bar item: about the machine used last, or the one it names.
        #[unsafe(method(menuAct:))]
        fn menu_act(&self, sender: &NSMenuItem) {
            let tag = sender.tag();
            let named = usize::try_from(tag - act::ITEM).ok().and_then(|i| self.ivars().borrow().items.get(i).map(|m| m.0.clone()));
            match named {
                Some(m) => self.handle_for(&m, act::LAUNCH),
                None => self.handle_for(&Config::load().machine, tag),
            }
        }

        /// The "…" of a machine in the list, and Machines (⌘[).
        #[unsafe(method(rowAct:))]
        fn row_act(&self, sender: &NSMenuItem) {
            self.handle(sender.tag());
        }

        #[unsafe(method(desktopPicked:))]
        fn desktop_picked(&self, sender: &NSButton) {
            if let Some(n) = &self.ivars().borrow().new
                && n.names.contains(&n.field.stringValue().to_string())
            {
                n.field.setStringValue(&ns(&n.names[sender.tag() as usize]));
                unsafe { n.field.selectText(None) };
            }
        }

        #[unsafe(method(page:))]
        fn page(&self, sender: &NSControl) {
            self.show_page(sender.tag() as usize);
        }

        #[unsafe(method(tick:))]
        fn tick(&self, _t: &NSTimer) {
            self.look();
            self.follow();
            let ask = ACCESS_READY.lock().unwrap().is_some() || crate::bridge::has_asked() || actions::older_setup().is_some();
            self.redraw();
            static TICKS: AtomicU32 = AtomicU32::new(0);
            let ticks = TICKS.fetch_add(1, Ordering::SeqCst);
            if ticks % 1200 == 1199 {
                show_logo(self.mtm(), self.ivars().borrow().logo.as_deref()); // every 10 minutes
            }
            if ask && NSApplication::sharedApplication(self.mtm()).modalWindow().is_none() {
                // not from here: the timer waits for its callback, and with it the window would freeze
                unsafe { self.performSelector_withObject_afterDelay(sel!(prompts), None, 0.0) };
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
            let ready = ACCESS_READY.lock().unwrap().take();
            if let Some((m, tag)) = ready {
                self.show();
                self.enter(&m, IMPORT);
                self.handle(tag);
            }
            if let Some((m, word)) = crate::bridge::asked() {
                self.go(word, "", &m);
            }
            self.offer_setup_upgrade();
        }
    }

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSApplicationDelegate for Controller {
        /// gnomac://machines, gnomac://settings[/page], gnomac://fullscreen, gnomac://update: for the machine used last.
        /// Any app or web page can open these, so nothing runs without the user seeing it: update asks first.
        #[unsafe(method(application:openURLs:))]
        fn open_urls(&self, _app: &NSApplication, urls: &NSArray<NSURL>) {
            for u in urls.iter() {
                let u = u.absoluteString().map(|s| s.to_string()).unwrap_or_default();
                let path = u.strip_prefix("gnomac://").unwrap_or("").trim_end_matches('/');
                let (what, page) = path.split_once('/').unwrap_or((path, ""));
                self.go(what, page, &Config::load().machine);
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

/// What a person would do with a question, while a picture is drawn (`pages::picture`), which opens no window.
struct Answer {
    yes: bool,
    /// typed into its field
    text: Option<String>,
    /// the desktop chosen for a new machine
    desktop: Option<usize>,
    /// a picture of the question itself, in this file
    file: Option<String>,
}
static ANSWER: Mutex<Option<Answer>> = Mutex::new(None);

/// Show a question. Was its first button clicked?
fn ask(a: &NSAlert) -> bool {
    let Some(answer) = &mut *ANSWER.lock().unwrap() else { return a.runModal() == NSAlertFirstButtonReturn };
    println!("? {} {} [{}] {}", a.messageText(), a.informativeText(), a.buttons().objectAtIndex(0).title(), if answer.yes { "yes" } else { "no" });
    if let Some(file) = answer.file.take() {
        a.layout();
        if let Some(v) = a.window().contentView() {
            style(&v, &NSColor::windowBackgroundColor(), 0.0, false);
            save_picture(&v, &file);
        }
    }
    answer.yes
}

fn confirm(mtm: MainThreadMarker, title: &str, text: &str, ok: &str) -> bool {
    let a = NSAlert::new(mtm);
    a.setMessageText(&ns(title));
    a.setInformativeText(&ns(text));
    a.setAlertStyle(NSAlertStyle::Warning);
    a.addButtonWithTitle(&ns(ok));
    a.addButtonWithTitle(&ns("Cancel"));
    ask(&a)
}

/// The same for what can't be undone: Return and Escape both leave everything as it is.
fn confirm_loss(mtm: MainThreadMarker, title: &str, text: &str, ok: &str) -> bool {
    let a = NSAlert::new(mtm);
    a.setMessageText(&ns(title));
    a.setInformativeText(&ns(text));
    a.setAlertStyle(NSAlertStyle::Warning);
    let go = a.addButtonWithTitle(&ns(ok));
    go.setHasDestructiveAction(true);
    go.setKeyEquivalent(&ns(""));
    let cancel = a.addButtonWithTitle(&ns("Cancel"));
    cancel.setKeyEquivalent(&ns("\r"));
    // a button has one key: Escape is this unseen one's, which clicks Cancel
    let escape = unsafe { NSButton::buttonWithTitle_target_action(&ns(""), Some(&cancel), Some(sel!(performClick:)), mtm) };
    escape.setKeyEquivalent(&ns("\u{1b}"));
    escape.setBordered(false);
    escape.setAccessibilityElement(false);
    escape.setFrameSize(NSSize::ZERO);
    a.setAccessoryView(Some(&escape));
    ask(&a)
}

/// macOS 27 guards Chrome's folder, and refuses without asking. A folder the person picks in macOS's own dialog may be read,
/// at once and next time too: it opens on the right one, so one click on Open is all. Then the tick goes on with the import.
fn ask_for_chrome(mtm: MainThreadMarker, machine: &str, then: isize) {
    let dir = crate::chrome::chrome_dir();
    let mut text = "macOS protects Chrome's data. Click Open to let Gnomac read Chrome's folder.";
    loop {
        let p = NSOpenPanel::openPanel(mtm);
        p.setCanChooseFiles(false);
        p.setCanChooseDirectories(true);
        p.setMessage(Some(&ns(text)));
        p.setDirectoryURL(Some(&NSURL::fileURLWithPath_isDirectory(&ns(&dir.to_string_lossy()), true)));
        if p.runModal() != NSModalResponseOK {
            return;
        }
        if p.URL().and_then(|u| u.path()).is_some_and(|c| std::path::Path::new(&c.to_string()) == dir) {
            break;
        }
        text = "That was another folder. This is Chrome's: click Open, without choosing anything in it.";
    }
    if crate::chrome::profiles().is_ok() {
        *ACCESS_READY.lock().unwrap() = Some((machine.into(), then));
    } else {
        log("Chrome's folder was chosen, and macOS still guards it");
        guide_full_disk_access(mtm, machine, then);
    }
}

/// If choosing the folder is not enough: Full Disk Access, a list that only takes apps added by hand. So: show Gnomac
/// in Finder (to drag in), open the pane, and watch for the permission, which reaches an app that runs.
fn guide_full_disk_access(mtm: MainThreadMarker, machine: &str, then: isize) {
    let machine = machine.to_string();
    if !confirm(
        mtm,
        "Let Gnomac read Mac Chrome's data", // T3's web settings live in Chrome too
        "macOS protects Chrome's data with Full Disk Access. Click Open Settings, then:\n\n\
         1. Drag Gnomac from the Finder window into the Full Disk Access list (or click + and choose Gnomac).\n\
         2. Make sure its switch is on.\n\
         3. If macOS offers Quit & Reopen, click Later: it works without.\n\n\
         Gnomac notices the permission and continues the import by itself.",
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
                *ACCESS_READY.lock().unwrap() = Some((machine, then));
                return;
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
/// 0: as it is; it can only grow
const DISK_GB: &[u64] = &[0, 128, 256, 512];

#[cfg(test)]
mod tests {
    #[test]
    fn percent_of_a_download() {
        assert_eq!(super::percent("Downloading Fedora 45: 35%"), Some(0.35));
        assert_eq!(super::percent("Unpacking Linux's disk"), None);
    }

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
