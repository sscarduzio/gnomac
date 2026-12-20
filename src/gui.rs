//! The app: one AppKit window plus a menu-bar item (objc2 bindings, no UI framework).
//! Work runs on background threads that write into `SHARED`; a 0.5 s timer on the main thread redraws from it.
use crate::app::{self, Config, Status};
use crate::bridge::Kind;
use crate::orb::{self, Detect};
use crate::provision::{self, EXTRAS};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

struct Shared {
    cfg: Option<Config>,
    status: Option<Status>,
    /// What the running operation is doing; None when idle
    busy: Option<String>,
    progress: f64,
    message: String,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared { cfg: None, status: None, busy: None, progress: 0.0, message: String::new() });
static REFRESH: AtomicBool = AtomicBool::new(true);

fn shared<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    f(&mut SHARED.lock().unwrap_or_else(|e| e.into_inner()))
}

fn cfg() -> Config {
    shared(|s| s.cfg.clone()).unwrap_or_else(Config::load)
}

fn log(line: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(app::log_path()) {
        let _ = writeln!(f, "{line}");
    }
}

/// Run `f` on a worker thread, showing `what` meanwhile; one operation at a time.
fn work(what: &str, f: impl FnOnce() -> Result<String, String> + Send + 'static) {
    if shared(|s| s.busy.replace(what.to_string())).is_some() {
        shared(|s| s.busy = Some(s.busy.take().unwrap_or_default())); // keep the running one
        return;
    }
    shared(|s| s.message = format!("{what}…"));
    log(&format!("== {what}"));
    std::thread::spawn(move || {
        let r = f();
        log(&format!("== result: {r:?}"));
        shared(|s| {
            s.busy = None;
            s.message = match r {
                Ok(m) => m,
                Err(e) => format!("⚠️ {e}"),
            };
        });
        REFRESH.store(true, Ordering::SeqCst);
    });
}

fn poller() {
    std::thread::spawn(|| {
        let mut ticks = 0;
        loop {
            if REFRESH.swap(false, Ordering::SeqCst) || ticks >= 12 {
                let c = cfg();
                let st = app::status(&c);
                shared(|s| s.status = Some(st));
                ticks = 0;
            }
            ticks += 1;
            std::thread::sleep(Duration::from_millis(250));
        }
    });
}

#[derive(Clone, Copy)]
#[repr(isize)]
enum Act {
    Setup = 1,
    Open,
    Close,
    Start,
    Stop,
    Delete,
    Finder,
    Log,
    GetOrb,
    Snapshot,
    Restore,
    Export,
    Camera,
    Mic,
    ExtraBase = 100, // + index into EXTRAS
    ShowWindow = 200,
}

struct Ivars {
    window: Retained<NSWindow>,
    orb: Retained<NSTextField>,
    machine: Retained<NSTextField>,
    setup: Retained<NSTextField>,
    message: Retained<NSTextField>,
    bar: Retained<NSProgressIndicator>,
    snapshots: Retained<NSPopUpButton>,
    buttons: Vec<(Act, Retained<NSButton>)>,
    checks: Vec<(isize, Retained<NSButton>)>,
    menu_items: Vec<(Act, Retained<NSMenuItem>)>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "OrbGnomeController"]
    #[ivars = Ivars]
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

        #[unsafe(method(tick:))]
        fn tick(&self, _t: &NSTimer) {
            self.redraw();
        }
    }

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSApplicationDelegate for Controller {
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

impl Controller {
    fn mtm(&self) -> MainThreadMarker {
        MainThreadMarker::from(self)
    }

    fn show(&self) {
        let w = &self.ivars().window;
        w.makeKeyAndOrderFront(None);
        NSApplication::sharedApplication(self.mtm()).activate();
    }

    fn handle(&self, tag: isize) {
        let mtm = self.mtm();
        let c = cfg();
        let st = shared(|s| s.status.clone()).unwrap_or_default();
        let m = c.machine.clone();
        let orb = st.orb();
        macro_rules! with_orb {
            ($what:expr, |$o:ident| $body:expr) => {{
                let Some($o) = orb.clone() else { return };
                let m = m.clone();
                let _ = &m;
                work($what, move || $body);
            }};
        }
        match tag {
            t if t == Act::Setup as isize => with_orb!("Setting up GNOME", |o| {
                let c = cfg();
                let mut n = 0.0;
                app::setup(&o, &c, &mut |ev| match ev {
                    provision::Event::Step { index, total, title, skipped } => {
                        n = (index as f64 + if skipped { 1.0 } else { 0.0 }) / total as f64;
                        let p = n;
                        shared(|s| {
                            s.progress = p;
                            s.message = format!("Step {} of {total}: {title}{}", index + 1, if skipped { " (done)" } else { "…" });
                        });
                        log(&format!("step {}/{total} {title} skipped={skipped}", index + 1));
                    }
                    provision::Event::Line(l) => log(l),
                })?;
                shared(|s| s.progress = 1.0);
                Ok("GNOME is set up. Click Open GNOME.".into())
            }),
            t if t == Act::Open as isize => with_orb!("Opening GNOME", |o| app::open_window(&o, &m).map(|_| "GNOME is open.".into())),
            t if t == Act::Close as isize => with_orb!("Closing GNOME", |o| app::close_window(&o, &m).map(|_| "GNOME closed.".into())),
            t if t == Act::Start as isize => with_orb!("Starting the machine", |o| o.run(&["start", &m]).map(|_| "Machine started.".into())),
            t if t == Act::Stop as isize => with_orb!("Stopping the machine", |o| o.run(&["stop", &m]).map(|_| "Machine stopped.".into())),
            t if t == Act::Delete as isize => {
                let text = format!("Every file inside '{m}' is lost: installed apps, settings, and the Linux home. Snapshots of it are deleted too. Files in your Mac home are not touched.");
                if confirm(mtm, &format!("Delete the machine '{m}'?"), &text, "Delete") {
                    with_orb!("Deleting the machine", |o| app::delete(&o, &m).map(|_| "Machine deleted.".into()));
                }
            }
            t if t == Act::Finder as isize => app::open_path(&orb::mac_dir_of(&m)),
            t if t == Act::Log as isize => {
                let _ = std::process::Command::new("/usr/bin/open").args(["-a", "Console"]).arg(app::log_path()).spawn();
            }
            t if t == Act::GetOrb as isize => {
                let _ = std::process::Command::new("/usr/bin/open").arg(orb::DOWNLOAD_URL).spawn();
            }
            t if t == Act::Snapshot as isize => with_orb!("Taking a snapshot", |o| o.run(&["snapshot", "create", &m]).map(|_| "Snapshot taken.".into())),
            t if t == Act::Restore as isize => {
                let Some(name) = self.ivars().snapshots.titleOfSelectedItem().map(|s| s.to_string()) else { return };
                let name = name.split("  (").next().unwrap_or_default().to_string();
                let text = format!("The machine stops, and everything in it is replaced by snapshot '{name}'. Changes since then are lost (take a snapshot first to keep them).");
                if confirm(mtm, &format!("Restore '{m}' from '{name}'?"), &text, "Restore") {
                    with_orb!("Restoring the snapshot", |o| o.run(&["snapshot", "restore", "-f", &m, &name]).map(|_| "Restored. Start the machine or open GNOME.".into()));
                }
            }
            t if t == Act::Export as isize => with_orb!("Exporting a full backup (the machine pauses meanwhile)", |o| {
                let f = app::export(&o, &m)?;
                app::open_path(&app::backup_dir());
                Ok(format!("Backup written: {}", f.display()))
            }),
            t if t == Act::Camera as isize || t == Act::Mic as isize => {
                let k = if t == Act::Camera as isize { Kind::Camera } else { Kind::Mic };
                let on = if k == Kind::Camera { st.camera } else { st.mic };
                with_orb!(if on { "Stopping the bridge" } else { "Starting the bridge" }, |o| {
                    if on { crate::bridge::stop(&o, &m, k) } else { crate::bridge::start(&o, &m, k) }
                        .map(|_| if on { "Bridge off.".into() } else { "Bridge on. macOS may ask once for permission for CamBridge.".into() })
                })
            }
            t if (Act::ExtraBase as isize..Act::ShowWindow as isize).contains(&t) => {
                let Some((id, _)) = EXTRAS.get((t - Act::ExtraBase as isize) as usize) else { return };
                let mut c = c;
                if c.extras.iter().any(|e| e == id) { c.extras.retain(|e| e != id) } else { c.extras.push(id.to_string()) }
                let _ = c.save();
                shared(|s| {
                    s.cfg = Some(c);
                    s.message = "Saved. Click Set up to install it (removing an extra does not uninstall it).".into();
                });
                REFRESH.store(true, Ordering::SeqCst);
            }
            t if t == Act::ShowWindow as isize => self.show(),
            _ => {}
        }
        self.redraw();
    }

    fn redraw(&self) {
        let iv = self.ivars();
        let (st, busy, progress, message, c) = shared(|s| (s.status.clone(), s.busy.clone(), s.progress, s.message.clone(), s.cfg.clone().unwrap_or_else(Config::load)));
        let st = st.unwrap_or_default();
        let ready = st.orb().is_some();
        iv.orb.setStringValue(&ns(&match &st.orb {
            None => "Checking for OrbStack…".into(),
            Some(Detect::Ready { version, .. }) => format!("OrbStack {version} ✓"),
            Some(Detect::NotInstalled) => "OrbStack is not installed. This app runs GNOME in OrbStack: install it, open it once, and come back (this window updates by itself).".into(),
            Some(Detect::TooOld(v)) => format!("OrbStack {v} is too old: version 2.3.0 or newer is needed (GPU and Linux GUI apps). Update it from its menu, then come back."),
            Some(Detect::NoCli) => "OrbStack is installed, but its command-line tool is missing. Reinstall OrbStack.".into(),
        }));
        let exists = st.machine.is_some();
        iv.machine.setStringValue(&ns(&match &st.machine {
            _ if !ready => String::new(),
            None => format!("Machine '{}': not created yet. Set up creates it (Fedora 44).", c.machine),
            Some(m) => format!("Machine '{}': {} · {} {} · {} on disk · files at ~/OrbStack/{}", m.name, m.state, m.distro, m.version, orb::human_bytes(m.disk_bytes), m.name),
        }));
        iv.setup.setStringValue(&ns(&match st.setup {
            _ if !exists => String::new(),
            None => "Setup: start the machine to check".into(),
            Some((d, t)) if d == t => format!("Setup: complete ({t} steps)"),
            Some((d, t)) => format!("Setup: {d} of {t} steps done. Click Set up to finish or update."),
        }));
        let msg = if message.is_empty() { st.error.clone().unwrap_or_default() } else { message };
        iv.message.setStringValue(&ns(&msg));
        iv.bar.setHidden(busy.is_none() || !busy.as_deref().unwrap_or_default().starts_with("Setting up"));
        iv.bar.setDoubleValue(progress * 100.0);

        let idle = busy.is_none();
        let running = st.running();
        let set_up = st.set_up();
        for (a, b) in &iv.buttons {
            let on = match a {
                Act::GetOrb => !ready,
                Act::Log => true,
                Act::Setup => ready && idle,
                Act::Open => ready && idle && exists && (set_up || !running),
                Act::Close => ready && idle && st.window,
                Act::Start => ready && idle && exists && !running,
                Act::Stop | Act::Snapshot | Act::Export => ready && idle && exists && (running || !matches!(a, Act::Stop)),
                Act::Finder => ready && exists,
                Act::Delete => ready && idle && exists,
                Act::Restore => ready && idle && !st.snapshots.is_empty(),
                _ => ready && idle,
            };
            b.setEnabled(on);
            if matches!(a, Act::GetOrb) {
                b.setHidden(ready);
            }
        }
        iv.buttons.iter().find(|(a, _)| matches!(a, Act::Setup)).map(|(_, b)| b.setTitle(&ns(if exists { "Set up / Repair" } else { "Set up GNOME" })));
        for (tag, b) in &iv.checks {
            let on = match *tag {
                t if t == Act::Camera as isize => st.camera,
                t if t == Act::Mic as isize => st.mic,
                t => EXTRAS.get((t - Act::ExtraBase as isize) as usize).is_some_and(|(id, _)| c.extras.iter().any(|e| e == id)),
            };
            b.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
            let bridge = *tag == Act::Camera as isize || *tag == Act::Mic as isize;
            b.setEnabled(ready && idle && (!bridge || (running && set_up)));
        }
        for (a, item) in &iv.menu_items {
            let (enabled, on) = match a {
                Act::Open => (ready && idle && exists, false),
                Act::Close => (ready && idle && st.window, false),
                Act::Camera => (ready && idle && running && set_up, st.camera),
                Act::Mic => (ready && idle && running && set_up, st.mic),
                _ => (true, false),
            };
            item.setEnabled(enabled);
            item.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
        }
        // Snapshot list: rebuild only when it changed (keeps the user's selection)
        let mut names: Vec<String> = st.snapshots.iter().rev().map(|s| format!("{}  ({})", s.name, s.created)).collect();
        if names.is_empty() {
            names.push("No snapshots".into());
        }
        let cur: Vec<String> = (0..iv.snapshots.numberOfItems()).map(|i| iv.snapshots.itemTitleAtIndex(i).to_string()).collect();
        if cur != names {
            iv.snapshots.removeAllItems();
            names.iter().for_each(|n| iv.snapshots.addItemWithTitle(&ns(n)));
        }
        iv.snapshots.setEnabled(!st.snapshots.is_empty());
    }
}

impl PartialEq<isize> for Act {
    fn eq(&self, o: &isize) -> bool {
        *self as isize == *o
    }
}
impl PartialEq for Act {
    fn eq(&self, o: &Act) -> bool {
        *self as isize == *o as isize
    }
}

fn label(mtm: MainThreadMarker, text: &str, bold: bool) -> Retained<NSTextField> {
    let l = NSTextField::wrappingLabelWithString(&ns(text), mtm);
    if bold {
        l.setFont(Some(&NSFont::boldSystemFontOfSize(17.0)));
    }
    l.setPreferredMaxLayoutWidth(560.0);
    l
}

fn row(mtm: MainThreadMarker, views: &[&NSView]) -> Retained<NSStackView> {
    let r = NSStackView::stackViewWithViews(&NSArray::from_slice(views), mtm);
    r.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    r.setSpacing(8.0);
    r
}

fn section(mtm: MainThreadMarker, title: &str) -> Retained<NSTextField> {
    let l = NSTextField::labelWithString(&ns(title), mtm);
    l.setFont(Some(&NSFont::boldSystemFontOfSize(13.0)));
    l
}

pub fn run() {
    let mtm = MainThreadMarker::new().expect("main thread");
    shared(|s| s.cfg = Some(Config::load()));
    let ns_app = NSApplication::sharedApplication(mtm);
    ns_app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            mtm.alloc(),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(600.0, 420.0)),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&ns("OrbGnome"));

    let mk_label = |t: &str| label(mtm, t, false);
    let orb_l = mk_label("Checking for OrbStack…");
    let machine_l = mk_label("");
    let setup_l = mk_label("");
    let message_l = mk_label("");
    message_l.setTextColor(Some(&NSColor::secondaryLabelColor()));
    let bar = NSProgressIndicator::new(mtm);
    bar.setIndeterminate(false);
    bar.setMinValue(0.0);
    bar.setMaxValue(100.0);
    bar.setHidden(true);
    let snapshots = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), NSRect::ZERO, false);

    // The controller is the buttons' target, so it must exist first: buttons are made by a closure over it.
    let ctrl = mtm.alloc::<Controller>().set_ivars(Ivars {
        window: window.clone(),
        orb: orb_l.clone(),
        machine: machine_l.clone(),
        setup: setup_l.clone(),
        message: message_l.clone(),
        bar: bar.clone(),
        snapshots: snapshots.clone(),
        buttons: vec![],
        checks: vec![],
        menu_items: vec![],
    });
    let ctrl: Retained<Controller> = unsafe { msg_send![super(ctrl), init] };
    let target: &AnyObject = ctrl.as_ref();

    let mut buttons = vec![];
    let mut button = |title: &str, a: Act| {
        let b = unsafe { NSButton::buttonWithTitle_target_action(&ns(title), Some(target), Some(sel!(act:)), mtm) };
        b.setTag(a as isize);
        buttons.push((a, b.clone()));
        b
    };
    let get_orb = button("Get OrbStack…", Act::GetOrb);
    let r_main = row(mtm, &[&button("Set up GNOME", Act::Setup), &button("Open GNOME", Act::Open), &button("Close GNOME", Act::Close), &button("Show Log", Act::Log)]);
    let r_machine = row(mtm, &[&button("Start", Act::Start), &button("Stop", Act::Stop), &button("Delete…", Act::Delete)]);
    let r_files = row(mtm, &[&button("Show Linux Files in Finder", Act::Finder)]);
    let r_snap = row(mtm, &[&snapshots, &button("Restore…", Act::Restore), &button("Take Snapshot", Act::Snapshot), &button("Export Backup", Act::Export)]);

    let mut checks = vec![];
    let mut check = |title: &str, tag: isize| {
        let b = unsafe { NSButton::checkboxWithTitle_target_action(&ns(title), Some(target), Some(sel!(act:)), mtm) };
        b.setTag(tag);
        checks.push((tag, b.clone()));
        b
    };
    let r_bridges = row(mtm, &[&check("Mac camera", Act::Camera as isize), &check("Mac microphone", Act::Mic as isize)]);
    let extra_boxes: Vec<_> = EXTRAS.iter().enumerate().map(|(i, (_, name))| check(name, Act::ExtraBase as isize + i as isize)).collect();
    let extra_views: Vec<&NSView> = extra_boxes.iter().map(|b| b.as_ref()).collect();
    let r_extras = row(mtm, &extra_views);

    let files_note = mk_label(&format!("Your Mac home is {} inside Linux too (\"Mac Home\" in Files). Sound works out of the box. In GNOME, tap Option for the overview; ⌘+key arrives as Ctrl+key.", app::mac_home()));
    files_note.setTextColor(Some(&NSColor::secondaryLabelColor()));

    let views: Vec<Retained<NSView>> = vec![
        label(mtm, "A full GNOME desktop, run by OrbStack", true).into_super().into_super(),
        orb_l.clone().into_super().into_super(),
        get_orb.clone().into_super().into_super(),
        machine_l.clone().into_super().into_super(),
        setup_l.clone().into_super().into_super(),
        bar.clone().into_super(),
        message_l.clone().into_super().into_super(),
        r_main.into_super(),
        section(mtm, "Machine").into_super().into_super(),
        r_machine.into_super(),
        r_files.into_super(),
        section(mtm, "Snapshots and backups").into_super().into_super(),
        r_snap.into_super(),
        section(mtm, "Bridges (only while on)").into_super().into_super(),
        r_bridges.into_super(),
        section(mtm, "Extras (installed by Set up)").into_super().into_super(),
        r_extras.into_super(),
        files_note.into_super().into_super(),
    ];
    let refs: Vec<&NSView> = views.iter().map(|v| v.as_ref()).collect();
    let stack = NSStackView::stackViewWithViews(&NSArray::from_slice(&refs), mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(NSLayoutAttribute::Leading);
    stack.setSpacing(10.0);
    stack.setEdgeInsets(NSEdgeInsets { top: 20.0, left: 20.0, bottom: 20.0, right: 20.0 });
    bar.setFrameSize(NSSize::new(560.0, 12.0));
    window.setContentView(Some(&stack));

    // Menu-bar item
    let mut menu_items = vec![];
    let menu = NSMenu::new(mtm);
    let mut item = |title: &str, a: Act, key: &str| {
        let it = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(title), Some(sel!(menuAct:)), &ns(key)) };
        unsafe { it.setTarget(Some(target)) };
        it.setTag(a as isize);
        menu_items.push((a, it.clone()));
        it
    };
    for (t, a) in [("Open GNOME", Act::Open), ("Close GNOME", Act::Close)] {
        menu.addItem(&item(t, a, ""));
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    for (t, a) in [("Mac Camera in Linux", Act::Camera), ("Mac Microphone in Linux", Act::Mic)] {
        menu.addItem(&item(t, a, ""));
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item("Show Window", Act::ShowWindow, ""));
    let quit = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns("Quit"), Some(sel!(terminate:)), &ns("q")) };
    menu.addItem(&quit);
    menu.setAutoenablesItems(false);
    let status_item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(b) = status_item.button(mtm) {
        match NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns("desktopcomputer"), Some(&ns("GNOME on Mac"))) {
            Some(img) => {
                img.setTemplate(true);
                b.setImage(Some(&img));
            }
            None => b.setTitle(&ns("GNOME")),
        }
    }
    status_item.setMenu(Some(&menu));

    // App menu: Quit (⌘Q) and Close Window (⌘W)
    let main_menu = NSMenu::new(mtm);
    let app_item = NSMenuItem::new(mtm);
    let app_menu = NSMenu::new(mtm);
    for (t, s, k) in [("Close Window", sel!(performClose:), "w"), ("Quit", sel!(terminate:), "q")] {
        app_menu.addItem(&*unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(t), Some(s), &ns(k)) });
    }
    app_item.setSubmenu(Some(&app_menu));
    main_menu.addItem(&app_item);
    ns_app.setMainMenu(Some(&main_menu));

    // Hand the widget lists to the controller (ivars are immutable after init, so rebuild via a raw write)
    unsafe {
        let iv = ctrl.ivars() as *const Ivars as *mut Ivars;
        (*iv).buttons = buttons;
        (*iv).checks = checks;
        (*iv).menu_items = menu_items;
    }

    ns_app.setDelegate(Some(ProtocolObject::from_ref(&*ctrl)));
    let _timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(0.5, target, sel!(tick:), None, true) };
    poller();
    window.center();
    ctrl.redraw();
    ctrl.show();
    let _keep = (status_item, ctrl);
    ns_app.run();
}
