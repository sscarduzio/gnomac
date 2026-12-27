//! The macOS side of Cmd capture: a session event tap on the main run loop, created only when the setting is on and
//! the user has granted Accessibility. It acts only while the desktop's window is frontmost and full screen.
use super::{CMD, Capture, Ev};
use crate::app::Config;
use crate::ax::{self, LINUX_APPS, trusted};
use crate::bridge::Retry;
use crate::provision::title_matches;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSScreen, NSWorkspace};
use objc2_foundation::{MainThreadMarker, NSArray, NSDictionary, NSNumber, NSString};
use std::cell::RefCell;
use std::ffi::c_void;
use std::io::Write;
use std::net::{Shutdown, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;

type Callback = extern "C" fn(*mut c_void, u32, *mut c_void, *mut c_void) -> *mut c_void;
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGEventTapCreate(tap: u32, place: u32, options: u32, mask: u64, cb: Callback, user: *mut c_void) -> *mut c_void;
    fn CGEventTapEnable(tap: *mut c_void, enable: bool);
    fn CGEventGetIntegerValueField(ev: *mut c_void, field: u32) -> i64;
    fn CGEventGetFlags(ev: *mut c_void) -> u64;
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> *mut c_void;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFMachPortCreateRunLoopSource(alloc: *const c_void, port: *mut c_void, order: isize) -> *mut c_void;
    fn CFRunLoopGetMain() -> *mut c_void;
    fn CFRunLoopAddSource(rl: *mut c_void, source: *mut c_void, mode: *const c_void);
    static kCFRunLoopCommonModes: *const c_void;
}
const KEY_DOWN: u32 = 10;
const KEY_UP: u32 = 11;
const FLAGS_CHANGED: u32 = 12;
const KEYCODE_FIELD: u32 = 9;
const DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;

#[derive(Default)]
struct Rt {
    tap: Option<usize>,
    cap: Capture,
    enabled: bool,
    active: bool,
    /// which window counts (Desktop::window_rule)
    window: String,
    desktop: &'static str,
    log: Option<fn(&str)>,
}
thread_local!(static RT: RefCell<Rt> = RefCell::new(Rt::default()));
/// The key helper's connection, for the machine it belongs to.
static CONN: Mutex<Option<(String, TcpStream)>> = Mutex::new(None);
static CONNECTING: AtomicBool = AtomicBool::new(false);
static RETRY: Mutex<Retry> = Mutex::new(Retry::new());
/// why the last try failed, for the window
static PROBLEM: Mutex<Option<String>> = Mutex::new(None);

pub fn status(cfg: &Config) -> String {
    let d = cfg.desktop.name();
    if !cfg.cmd_capture {
        return match cfg.desktop.launcher() {
            Some(l) => format!("Off: Cmd stays with macOS (Option opens the {l} in {d})"),
            None => format!("Off: Cmd stays with macOS, and {d}'s own shortcuts, which need it, don't work"),
        };
    }
    if !trusted() {
        return "Waiting for you to allow Gnomac in Privacy & Security → Accessibility. Already on there? Remove it with −, then add it again".into();
    }
    if let Some(e) = PROBLEM.lock().unwrap().as_ref() {
        if e == crate::bridge::LAN_DENIED {
            return e.clone();
        }
        return format!("Can't reach {d}'s key helper, trying again (Repair if this stays): {e}");
    }
    RT.with(|r| {
        let r = r.borrow();
        match (r.active, r.cap.escaped()) {
            (_, true) => format!("Released with Control-Option-Esc: Cmd is back with macOS until {d} leaves the front"),
            (true, _) => format!("Capturing: Cmd chords go to {d} as Super. Control-Option-Esc releases"),
            _ => format!("Ready: in full screen, Cmd chords (Cmd-Tab, Cmd-Space…) go to {d} as Super"),
        }
    })
}

/// Called every half second by the GUI: follows the setting and permission, keeps the helper connection, and
/// notices the desktop leaving the front (which releases every held key). `busy`: an action runs (it may be stopping
/// the machine): no new connection now.
pub fn tick(cfg: &Config, busy: bool, log: fn(&str)) {
    let enabled = cfg.cmd_capture && trusted();
    let window = cfg.desktop.window_rule(cfg.machine());
    let changed = RT.with(|r| {
        let mut r = r.borrow_mut();
        r.log = Some(log);
        r.desktop = cfg.desktop.name();
        r.window.clone_from(&window);
        let changed = r.enabled != enabled;
        r.enabled = enabled;
        if enabled && r.tap.is_none() {
            r.tap = create().map(|p| p as usize);
            if r.tap.is_none() {
                log("cmd capture: could not create the event tap");
            }
        }
        if let Some(t) = r.tap {
            unsafe { CGEventTapEnable(t as *mut c_void, enabled) };
        }
        changed
    });
    if changed {
        log(&format!("cmd capture: {}", if enabled { "enabled" } else { "disabled" }));
    }
    let front = if enabled { front(&window) } else { Front::No };
    let other = CONN.lock().unwrap().as_ref().is_some_and(|(m, _)| !enabled || m != cfg.machine());
    if other {
        update_active(false); // key-ups for the old machine
        if let Some((_, s)) = CONN.lock().unwrap().take() {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
    update_active(front == Front::FullScreen);
    if front == Front::No {
        *PROBLEM.lock().unwrap() = None;
    } else if CONN.lock().unwrap().is_none() && !busy && !CONNECTING.load(SeqCst) && RETRY.lock().unwrap().due(cfg.machine()) {
        connect(cfg.machine().into(), log); // before it is full screen: the first Cmd chord there must not be lost
    }
}

fn update_active(front: bool) {
    let connected = CONN.lock().unwrap().is_some();
    let out = RT.with(|r| {
        let mut r = r.borrow_mut();
        let active = front && connected && r.enabled;
        if let (true, Some(l)) = (active != r.active, r.log) {
            l(&if active { format!("cmd capture: {} in front, capturing", r.desktop) } else { "cmd capture: not capturing".into() });
        }
        r.active = active;
        if active { vec![] } else { r.cap.event(false, Ev::Flags { code: 0, flags: 0 }).1 }
    });
    send(&out);
}

fn connect(machine: String, log: fn(&str)) {
    CONNECTING.store(true, SeqCst);
    std::thread::spawn(move || {
        // Connected only once the helper says the desktop can take keys: until then Cmd stays with macOS
        match crate::bridge::dial(&machine, crate::bridge::KEYS_PORT).and_then(|s| Ok((s.try_clone().map_err(|e| e.to_string())?, s))) {
            Ok((rd, s)) => {
                *CONN.lock().unwrap() = Some((machine, s));
                *PROBLEM.lock().unwrap() = None;
                *RETRY.lock().unwrap() = Retry::new();
                std::thread::spawn(move || hang_up(rd, log));
                log("cmd capture: connected to the machine's key helper");
            }
            Err(e) => {
                let advice = if e == crate::bridge::LAN_DENIED { "" } else { "; run Set up / Repair if this stays" };
                log(&format!("cmd capture: key helper not reachable ({e}){advice}"));
                *PROBLEM.lock().unwrap() = Some(e);
                RETRY.lock().unwrap().failed(Duration::from_secs(5));
            }
        }
        CONNECTING.store(false, SeqCst);
    });
}

/// The helper sends nothing: this returns when it closes the connection (the desktop ended or restarted). Cmd is then
/// macOS's again without waiting for a key to fail.
fn hang_up(mut rd: TcpStream, log: fn(&str)) {
    let _ = std::io::copy(&mut rd, &mut std::io::sink());
    let mut c = CONN.lock().unwrap();
    if c.as_ref().is_some_and(|(_, s)| s.local_addr().ok() == rd.local_addr().ok()) {
        *c = None; // the next tick notices, and connects again
        log("cmd capture: the machine's key helper hung up");
    }
}

fn send(keys: &[(u32, bool)]) {
    if keys.is_empty() {
        return;
    }
    let mut c = CONN.lock().unwrap();
    if let Some((_, s)) = c.as_mut() {
        let msg: String = keys.iter().map(|(k, d)| format!("{k} {}\n", u8::from(*d))).collect();
        if s.write_all(msg.as_bytes()).is_err() {
            *c = None; // the next tick reconnects
            drop(c);
            RT.with(|r| r.borrow_mut().active = false); // Cmd goes back to macOS, not into a dead socket
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Front {
    No,
    Window,
    /// it covers its screen (macOS full screen)
    FullScreen,
}

/// Is the window that `rule` names (Desktop::window_rule) the frontmost one?
fn front(rule: &str) -> Front {
    look(rule).unwrap_or(Front::No)
}

fn look(rule: &str) -> Option<Front> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    if app.bundleIdentifier()?.to_string() != LINUX_APPS {
        return None;
    }
    let pid = app.processIdentifier();
    let screens: Vec<(f64, f64)> = NSScreen::screens(MainThreadMarker::new()?).iter().map(|s| (s.frame().size.width, s.frame().size.height)).collect();
    // On-screen windows, front to back (kCGWindowListOptionOnScreenOnly | ExcludeDesktopElements).
    let list: Retained<NSArray<NSDictionary<NSString, AnyObject>>> = unsafe { Retained::from_raw(CGWindowListCopyWindowInfo(1 | 16, 0).cast()) }?;
    let get = |d: &NSDictionary<NSString, AnyObject>, k: &str| d.objectForKey(&NSString::from_str(k));
    let num = |o: Option<Retained<AnyObject>>| o.and_then(|o| o.downcast::<NSNumber>().ok()).map(|n| n.doubleValue());
    let d = list.iter().find(|d| num(get(d, "kCGWindowLayer")) == Some(0.0) && num(get(d, "kCGWindowOwnerPID")) == Some(pid as f64))?;
    // Titles need Screen Recording here; without it, Accessibility (which capturing needs anyway) tells the focused one.
    let title = get(&d, "kCGWindowName").and_then(|o| o.downcast::<NSString>().ok()).map(|s| s.to_string()).filter(|t| !t.is_empty());
    if !title_matches(rule, &title.or_else(|| ax::focused_title(pid))?) {
        return None;
    }
    let b = get(&d, "kCGWindowBounds")?.downcast::<NSDictionary>().ok()?;
    let (w, h) = (num(b.objectForKey(&*NSString::from_str("Width")))?, num(b.objectForKey(&*NSString::from_str("Height")))?);
    // Full screen sits below the camera housing, so allow for that strip.
    let full = screens.iter().any(|(sw, sh)| (w - sw).abs() < 1.0 && h >= sh - 60.0);
    Some(if full { Front::FullScreen } else { Front::Window })
}

fn create() -> Option<*mut c_void> {
    let mask = (1u64 << KEY_DOWN) | (1 << KEY_UP) | (1 << FLAGS_CHANGED);
    // kCGSessionEventTap, kCGHeadInsertEventTap, kCGEventTapOptionDefault (may drop events)
    let t = unsafe { CGEventTapCreate(1, 0, 0, mask, callback, std::ptr::null_mut()) };
    if t.is_null() {
        return None;
    }
    unsafe {
        let src = CFMachPortCreateRunLoopSource(std::ptr::null(), t, 0);
        CFRunLoopAddSource(CFRunLoopGetMain(), src, kCFRunLoopCommonModes);
    }
    Some(t)
}

extern "C" fn callback(_proxy: *mut c_void, ty: u32, ev: *mut c_void, _user: *mut c_void) -> *mut c_void {
    if ty == DISABLED_BY_TIMEOUT {
        RT.with(|r| {
            if let (Some(t), true) = (r.borrow().tap, r.borrow().enabled) {
                unsafe { CGEventTapEnable(t as *mut c_void, true) };
            }
        });
        return ev;
    }
    if !matches!(ty, KEY_DOWN | KEY_UP | FLAGS_CHANGED) {
        return ev;
    }
    let code = unsafe { CGEventGetIntegerValueField(ev, KEYCODE_FIELD) } as u16;
    let flags = unsafe { CGEventGetFlags(ev) };
    let e = if ty == FLAGS_CHANGED { Ev::Flags { code, flags } } else { Ev::Key { code, down: ty == KEY_DOWN, flags } };
    // Cmd going down is when capture matters: check the front window then, not on every key.
    if matches!(e, Ev::Flags { code: 54 | 55, flags } if flags & CMD != 0) {
        let rule = RT.with(|r| r.borrow().enabled.then(|| r.borrow().window.clone()));
        update_active(rule.is_some_and(|r| front(&r) == Front::FullScreen));
    }
    let (swallow, out) = RT.with(|r| {
        let mut r = r.borrow_mut();
        let a = r.active;
        r.cap.event(a, e)
    });
    send(&out);
    if swallow { std::ptr::null_mut() } else { ev }
}
