//! Cmd as Super while GNOME is the frontmost full-screen window. OrbStack never passes Cmd to Linux and macOS keeps
//! Cmd-Tab, Cmd-Space and Mission Control for itself, so a session event tap (needs the Accessibility permission,
//! granted by the user) takes Cmd chords and sends them to GNOME through key-sink.py in the machine. Everything else
//! keeps going through OrbStack. Control-Option-Esc hands the keyboard back to macOS until GNOME leaves the front.
//! Nothing here logs which keys were pressed: only capture state.

use std::collections::BTreeSet;

pub const CMD: u64 = 1 << 20;
pub const ALT: u64 = 1 << 19;
pub const CTRL: u64 = 1 << 18;
const SHIFT: u64 = 1 << 17;
const KEY_LEFTALT: u32 = 56;
const KEY_LEFTMETA: u32 = 125;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ev {
    Key {
        code: u16,
        down: bool,
        flags: u64,
    },
    /// A modifier changed: `code` is the Mac key code of the modifier, `flags` the new modifier state.
    Flags {
        code: u16,
        flags: u64,
    },
}

/// The capture decisions, without macOS: what to swallow and which evdev (code, down) to send to GNOME.
#[derive(Default)]
pub struct Capture {
    sent: BTreeSet<u32>,
    cmd: bool,
    escaped: bool,
}

impl Capture {
    /// `active`: GNOME's window is frontmost and full screen, the setting is on and the helper is connected.
    /// Returns (swallow the Mac event, keys to send to GNOME).
    pub fn event(&mut self, active: bool, ev: Ev) -> (bool, Vec<(u32, bool)>) {
        if !active {
            self.escaped = false; // GNOME left the front: capture again when it is back
            return (false, self.release());
        }
        if self.escaped {
            return (false, vec![]);
        }
        let mut out = vec![];
        match ev {
            Ev::Flags { code: 54 | 55, flags } => {
                let now = flags & CMD != 0;
                if now == self.cmd {
                    return (true, out);
                }
                self.cmd = now;
                if !now {
                    if self.sent.remove(&KEY_LEFTMETA) {
                        out.push((KEY_LEFTMETA, false));
                    } else {
                        // A lone Cmd tap opens the overview, like a lone Option tap (GNOME's overlay key here).
                        out.extend([(KEY_LEFTALT, true), (KEY_LEFTALT, false)]);
                    }
                }
                (true, out)
            }
            Ev::Flags { code, flags } => {
                let Some((ev_code, bit)) = modifier(code) else { return (false, out) };
                let down = flags & bit != 0;
                if self.cmd && down {
                    self.super_down(&mut out);
                    self.sent.insert(ev_code);
                    out.push((ev_code, true));
                    (true, out)
                } else if !down && self.sent.remove(&ev_code) {
                    out.push((ev_code, false));
                    (true, out)
                } else {
                    (false, out)
                }
            }
            Ev::Key { code: 53, down: true, flags } if flags & (CTRL | ALT | CMD) == CTRL | ALT => {
                self.escaped = true;
                (true, self.release())
            }
            Ev::Key { code, down, .. } => {
                let mapped = evdev(code);
                if self.cmd {
                    if let Some(c) = mapped {
                        self.super_down(&mut out);
                        if down {
                            self.sent.insert(c);
                        } else {
                            self.sent.remove(&c);
                        }
                        out.push((c, down));
                    }
                    (true, out) // an unmapped key with Cmd held goes nowhere rather than to OrbStack
                } else if let Some(c) = mapped.filter(|c| !down && self.sent.remove(c)) {
                    out.push((c, false)); // pressed with Cmd, released after it
                    (true, out)
                } else {
                    (false, out)
                }
            }
        }
    }

    pub fn escaped(&self) -> bool {
        self.escaped
    }

    fn super_down(&mut self, out: &mut Vec<(u32, bool)>) {
        if self.sent.insert(KEY_LEFTMETA) {
            out.push((KEY_LEFTMETA, true));
        }
    }

    /// Key-ups for everything GNOME still has held from us.
    fn release(&mut self) -> Vec<(u32, bool)> {
        self.cmd = false;
        std::mem::take(&mut self.sent).into_iter().map(|c| (c, false)).collect()
    }
}

/// Mac modifier key code -> (evdev code, its flag bit).
fn modifier(code: u16) -> Option<(u32, u64)> {
    Some(match code {
        56 => (42, SHIFT),
        60 => (54, SHIFT),
        59 => (29, CTRL),
        62 => (97, CTRL),
        58 => (56, ALT),
        61 => (100, ALT),
        _ => return None,
    })
}

/// Mac virtual key code (ANSI/ISO position) -> Linux evdev key code.
pub fn evdev(mac: u16) -> Option<u32> {
    const T: &[(u16, u32)] = &[
        (0, 30),
        (1, 31),
        (2, 32),
        (3, 33),
        (4, 35),
        (5, 34),
        (6, 44),
        (7, 45),
        (8, 46),
        (9, 47),
        (10, 86),
        (11, 48),
        (12, 16),
        (13, 17),
        (14, 18),
        (15, 19),
        (16, 21),
        (17, 20),
        (18, 2),
        (19, 3),
        (20, 4),
        (21, 5),
        (22, 7),
        (23, 6),
        (24, 13),
        (25, 10),
        (26, 8),
        (27, 12),
        (28, 9),
        (29, 11),
        (30, 27),
        (31, 24),
        (32, 22),
        (33, 26),
        (34, 23),
        (35, 25),
        (36, 28),
        (37, 38),
        (38, 36),
        (39, 40),
        (40, 37),
        (41, 39),
        (42, 43),
        (43, 51),
        (44, 53),
        (45, 49),
        (46, 50),
        (47, 52),
        (48, 15),
        (49, 57),
        (50, 41),
        (51, 14),
        (53, 1),
        (96, 63),
        (97, 64),
        (98, 65),
        (99, 61),
        (100, 66),
        (101, 67),
        (103, 87),
        (109, 68),
        (111, 88),
        (114, 110),
        (115, 102),
        (116, 104),
        (117, 111),
        (118, 62),
        (119, 107),
        (120, 60),
        (121, 109),
        (122, 59),
        (123, 105),
        (124, 106),
        (125, 108),
        (126, 103),
    ];
    T.iter().find(|(m, _)| *m == mac).map(|(_, e)| *e)
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: u16 = 17; // Mac "T" -> evdev 20
    fn cmd(c: &mut Capture, on: bool) -> (bool, Vec<(u32, bool)>) {
        c.event(true, Ev::Flags { code: 55, flags: if on { CMD } else { 0 } })
    }
    fn key(c: &mut Capture, code: u16, down: bool, flags: u64) -> (bool, Vec<(u32, bool)>) {
        c.event(true, Ev::Key { code, down, flags })
    }

    #[test]
    fn evdev_table_invariants() {
        let all: Vec<(u16, u32)> = (0..=127).filter_map(|m| evdev(m).map(|e| (m, e))).collect();
        let evs: std::collections::HashSet<u32> = all.iter().map(|&(_, e)| e).collect();
        assert_eq!(evs.len(), all.len(), "two Mac keys map to one evdev code");
        // no modifiers: Mac 54-63 (Cmd, Shift, Caps, Option, Control, Fn), evdev Ctrl/Shift/Alt/Meta/Caps
        assert!(all.iter().all(|&(m, _)| !(54..=63).contains(&m)), "Mac modifier in the table");
        assert!(evs.iter().all(|e| ![29, 42, 54, 56, 58, 97, 100, 125, 126].contains(e)), "evdev modifier in the table");
        assert_eq!(evdev(T), Some(20));
    }

    #[test]
    fn cmd_chord_becomes_super_chord() {
        let mut c = Capture::default();
        assert_eq!(cmd(&mut c, true), (true, vec![]));
        assert_eq!(key(&mut c, T, true, CMD), (true, vec![(125, true), (20, true)]));
        assert_eq!(key(&mut c, T, false, CMD), (true, vec![(20, false)]));
        assert_eq!(cmd(&mut c, false), (true, vec![(125, false)]));
    }

    #[test]
    fn lone_cmd_tap_opens_overview() {
        let mut c = Capture::default();
        cmd(&mut c, true);
        assert_eq!(cmd(&mut c, false), (true, vec![(56, true), (56, false)]));
    }

    #[test]
    fn keys_without_cmd_pass_to_orbstack() {
        let mut c = Capture::default();
        assert_eq!(key(&mut c, T, true, 0), (false, vec![]));
        assert_eq!(c.event(true, Ev::Flags { code: 56, flags: SHIFT }), (false, vec![]));
    }

    #[test]
    fn key_released_after_cmd_is_released_in_gnome() {
        let mut c = Capture::default();
        cmd(&mut c, true);
        key(&mut c, T, true, CMD);
        assert_eq!(cmd(&mut c, false), (true, vec![(125, false)]));
        assert_eq!(key(&mut c, T, false, 0), (true, vec![(20, false)]));
        assert_eq!(key(&mut c, T, true, 0), (false, vec![]), "next plain T goes through OrbStack again");
    }

    #[test]
    fn modifier_with_cmd_is_forwarded() {
        let mut c = Capture::default();
        cmd(&mut c, true);
        assert_eq!(c.event(true, Ev::Flags { code: 56, flags: CMD | SHIFT }), (true, vec![(125, true), (42, true)]));
        assert_eq!(c.event(true, Ev::Flags { code: 56, flags: CMD }), (true, vec![(42, false)]));
    }

    #[test]
    fn focus_loss_releases_everything_held() {
        let mut c = Capture::default();
        cmd(&mut c, true);
        key(&mut c, T, true, CMD);
        let (swallow, mut out) = c.event(false, Ev::Key { code: T, down: false, flags: 0 });
        out.sort();
        assert!(!swallow);
        assert_eq!(out, vec![(20, false), (125, false)]);
        assert_eq!(cmd(&mut c, false), (true, vec![]), "state was reset: no stray Super or overview");
    }

    #[test]
    fn escape_chord_hands_keyboard_back_until_focus_returns() {
        let mut c = Capture::default();
        cmd(&mut c, true);
        key(&mut c, T, true, CMD);
        let (swallow, mut out) = key(&mut c, 53, true, CTRL | ALT);
        out.sort();
        assert!(swallow && c.escaped());
        assert_eq!(out, vec![(20, false), (125, false)]);
        assert_eq!(cmd(&mut c, true), (false, vec![]), "escaped: Cmd goes to macOS");
        c.event(false, Ev::Flags { code: 55, flags: 0 }); // another app in front
        assert!(!c.escaped());
        assert_eq!(cmd(&mut c, true), (true, vec![]), "GNOME back in front: captured again");
    }

    #[test]
    fn keymap_spot_checks() {
        assert_eq!(evdev(0), Some(30)); // A
        assert_eq!(evdev(48), Some(15)); // Tab
        assert_eq!(evdev(49), Some(57)); // Space
        assert_eq!(evdev(126), Some(103)); // Up
        assert_eq!(evdev(57), None); // Caps Lock: not forwarded
    }
}

/// The macOS side: a session event tap on the main run loop, created only when the setting is on and the user has
/// granted Accessibility. It acts only while GNOME's window is frontmost and full screen.
pub mod tap {
    use super::{CMD, Capture, Ev};
    use crate::{app, orb};
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{NSScreen, NSWorkspace};
    use objc2_foundation::{MainThreadMarker, NSArray, NSDictionary, NSNumber, NSString, NSURL};
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::io::Write;
    use std::net::TcpStream;
    use std::sync::Mutex;
    use std::time::Duration;

    type Callback = extern "C" fn(*mut c_void, u32, *mut c_void, *mut c_void) -> *mut c_void;
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn CGEventTapCreate(tap: u32, place: u32, options: u32, mask: u64, cb: Callback, user: *mut c_void) -> *mut c_void;
        fn CGEventTapEnable(tap: *mut c_void, enable: bool);
        fn CGEventGetIntegerValueField(ev: *mut c_void, field: u32) -> i64;
        fn CGEventGetFlags(ev: *mut c_void) -> u64;
        fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> *mut c_void;
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
        fn AXUIElementCreateApplication(pid: i32) -> *mut c_void;
        fn AXUIElementCopyAttributeValue(el: *mut c_void, attr: *const c_void, out: *mut *mut c_void) -> i32;
        fn AXUIElementSetAttributeValue(el: *mut c_void, attr: *const c_void, value: *const c_void) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFMachPortCreateRunLoopSource(alloc: *const c_void, port: *mut c_void, order: isize) -> *mut c_void;
        fn CFRunLoopGetMain() -> *mut c_void;
        fn CFRunLoopAddSource(rl: *mut c_void, source: *mut c_void, mode: *const c_void);
        static kCFRunLoopCommonModes: *const c_void;
        static kCFBooleanTrue: *const c_void;
        static kCFBooleanFalse: *const c_void;
        fn CFArrayGetCount(a: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(a: *const c_void, i: isize) -> *mut c_void;
        fn CFRelease(o: *const c_void);
    }
    const KEY_DOWN: u32 = 10;
    const KEY_UP: u32 = 11;
    const FLAGS_CHANGED: u32 = 12;
    const KEYCODE_FIELD: u32 = 9;
    const DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
    const LINUX_APPS: &str = "dev.kdrag0n.MacVirt.wayland-host"; // OrbStack's window host for Linux GUI apps
    pub const PORT: u16 = crate::bridge::KEYS_PORT;

    #[derive(Default)]
    struct Rt {
        tap: Option<usize>,
        cap: Capture,
        enabled: bool,
        active: bool,
        machine: String,
        log: Option<fn(&str)>,
    }
    thread_local!(static RT: RefCell<Rt> = RefCell::new(Rt::default()));
    static CONN: Mutex<Option<TcpStream>> = Mutex::new(None);
    static CONNECTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    /// Real macOS full screen (its own Space) for the GNOME window, through Accessibility: OrbStack's own
    /// full screen leaves a see-through title strip. `on` None toggles. Needs `trusted()`.
    pub fn ax_fullscreen(title: &str, on: Option<bool>) -> Result<(), String> {
        let ns = |s: &str| NSString::from_str(s);
        let pid = NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .find(|a| a.bundleIdentifier().map(|b| b.to_string()).as_deref() == Some(LINUX_APPS))
            .map(|a| a.processIdentifier())
            .ok_or("OrbStack's Linux Apps is not running")?;
        let (windows, title_a, fs_a) = (ns("AXWindows"), ns("AXTitle"), ns("AXFullScreen"));
        let attr = |r: &NSString| (r as *const NSString).cast::<c_void>();
        unsafe {
            let app = AXUIElementCreateApplication(pid);
            let mut list = std::ptr::null_mut();
            let err = AXUIElementCopyAttributeValue(app, attr(&windows), &mut list);
            CFRelease(app);
            if err != 0 || list.is_null() {
                return Err(format!("could not list OrbStack's windows (accessibility error {err})"));
            }
            let mut r = Err("the GNOME window is not on screen".to_string());
            for i in 0..CFArrayGetCount(list) {
                let w = CFArrayGetValueAtIndex(list, i);
                let mut t = std::ptr::null_mut();
                if AXUIElementCopyAttributeValue(w, attr(&title_a), &mut t) != 0 || t.is_null() {
                    continue;
                }
                let matches = (*t.cast::<NSString>()).to_string() == title;
                CFRelease(t);
                if !matches {
                    continue;
                }
                let mut cur = std::ptr::null_mut();
                let now = AXUIElementCopyAttributeValue(w, attr(&fs_a), &mut cur) == 0 && cur.cast_const() == kCFBooleanTrue;
                if !cur.is_null() {
                    CFRelease(cur);
                }
                let want = on.unwrap_or(!now);
                let e = AXUIElementSetAttributeValue(w, attr(&fs_a), if want { kCFBooleanTrue } else { kCFBooleanFalse });
                r = if e == 0 { Ok(()) } else { Err(format!("macOS refused full screen (accessibility error {e})")) };
                break;
            }
            CFRelease(list);
            r
        }
    }

    pub fn trusted() -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    /// Asks macOS to list Gnomac under Accessibility and opens that pane. The user decides there.
    pub fn ask_permission() {
        let key = NSString::from_str("AXTrustedCheckOptionPrompt");
        let opts = NSDictionary::from_slices(&[&*key], &[&*NSNumber::new_bool(true)]);
        unsafe { AXIsProcessTrustedWithOptions(Retained::as_ptr(&opts).cast()) };
        if let Some(u) = NSURL::URLWithString(&NSString::from_str("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")) {
            NSWorkspace::sharedWorkspace().openURL(&u);
        }
    }

    pub fn status(cfg: &app::Config) -> String {
        if !cfg.cmd_capture {
            return "Off: Cmd stays with macOS (Option opens the overview)".into();
        }
        if !trusted() {
            return "Waiting for you to allow Gnomac in Privacy & Security → Accessibility".into();
        }
        RT.with(|r| {
            let r = r.borrow();
            match (r.active, r.cap.escaped(), CONN.lock().map(|c| c.is_some()).unwrap_or(false)) {
                (_, true, _) => "Released with Control-Option-Esc: Cmd is back with macOS until GNOME leaves the front".into(),
                (true, _, true) => "Capturing: Cmd chords go to GNOME as Super. Control-Option-Esc releases".into(),
                _ => "Ready: in full screen, Cmd chords (Cmd-Tab, Cmd-Space…) go to GNOME as Super".into(),
            }
        })
    }

    /// Called every half second by the GUI: follows the setting and permission, keeps the helper connection, and
    /// notices GNOME leaving the front (which releases every held key).
    pub fn tick(cfg: &app::Config, log: fn(&str)) {
        let enabled = cfg.cmd_capture && trusted();
        let changed = RT.with(|r| {
            let mut r = r.borrow_mut();
            r.log = Some(log);
            r.machine = cfg.machine.clone();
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
        let front = enabled && gnome_front();
        update_active(front);
        if front && CONN.lock().map(|c| c.is_none()).unwrap_or(false) {
            connect(cfg.machine.clone(), log);
        }
    }

    fn update_active(front: bool) {
        let connected = CONN.lock().map(|c| c.is_some()).unwrap_or(false);
        let out = RT.with(|r| {
            let mut r = r.borrow_mut();
            let active = front && connected && r.enabled;
            if let (true, Some(l)) = (active != r.active, r.log) {
                l(&format!("cmd capture: {}", if active { "GNOME in front, capturing" } else { "not capturing" }));
            }
            r.active = active;
            if active { vec![] } else { r.cap.event(false, Ev::Flags { code: 0, flags: 0 }).1 }
        });
        send(&out);
    }

    fn connect(machine: String, log: fn(&str)) {
        use std::sync::atomic::Ordering::SeqCst;
        if CONNECTING.swap(true, SeqCst) {
            return;
        }
        std::thread::spawn(move || {
            let r = (|| -> Result<TcpStream, String> {
                let o = orb::require()?;
                let token = crate::bridge::token(&o, &machine)?;
                let addr = std::net::ToSocketAddrs::to_socket_addrs(&(format!("{machine}.orb.local").as_str(), PORT))
                    .map_err(|e| e.to_string())?
                    .next()
                    .ok_or("no address")?;
                let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| e.to_string())?;
                s.set_nodelay(true).ok();
                writeln!(s, "{token}").map_err(|e| e.to_string())?;
                // Connected only once the helper says GNOME can take keys: until then Cmd stays with macOS
                crate::bridge::await_ack(&mut s)?;
                Ok(s)
            })();
            match r {
                Ok(s) => {
                    *CONN.lock().unwrap() = Some(s);
                    log("cmd capture: connected to the machine's key helper");
                }
                Err(e) => log(&format!("cmd capture: key helper not reachable ({e}); run Set up / Repair if this stays")),
            }
            std::thread::sleep(Duration::from_secs(2)); // no tighter retry loop than this
            CONNECTING.store(false, SeqCst);
        });
    }

    fn send(keys: &[(u32, bool)]) {
        if keys.is_empty() {
            return;
        }
        let mut c = CONN.lock().unwrap();
        if let Some(s) = c.as_mut() {
            let msg: String = keys.iter().map(|(k, d)| format!("{k} {}\n", u8::from(*d))).collect();
            if s.write_all(msg.as_bytes()).is_err() {
                *c = None; // the next tick reconnects
                drop(c);
                RT.with(|r| r.borrow_mut().active = false); // Cmd goes back to macOS, not into a dead socket
            }
        }
    }

    /// GNOME's window is the frontmost window and covers its screen (macOS full screen).
    fn gnome_front() -> bool {
        let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication() else { return false };
        if app.bundleIdentifier().map(|b| b.to_string()).as_deref() != Some(LINUX_APPS) {
            return false;
        }
        let pid = app.processIdentifier();
        let Some(mtm) = MainThreadMarker::new() else { return false };
        let screens: Vec<(f64, f64)> = NSScreen::screens(mtm).iter().map(|s| (s.frame().size.width, s.frame().size.height)).collect();
        // On-screen windows, front to back (kCGWindowListOptionOnScreenOnly | ExcludeDesktopElements).
        let p = unsafe { CGWindowListCopyWindowInfo(1 | 16, 0) };
        if p.is_null() {
            return false;
        }
        let list: Retained<NSArray<NSDictionary<NSString, AnyObject>>> = unsafe { Retained::from_raw(p.cast()) }.expect("window list");
        let get = |d: &NSDictionary<NSString, AnyObject>, k: &str| d.objectForKey(&NSString::from_str(k));
        let num = |o: Option<Retained<AnyObject>>| o.and_then(|o| o.downcast::<NSNumber>().ok()).map(|n| n.doubleValue());
        for d in list.iter() {
            if num(get(&d, "kCGWindowLayer")) != Some(0.0) || num(get(&d, "kCGWindowOwnerPID")) != Some(pid as f64) {
                continue;
            }
            // Window titles need Screen Recording; without it the name is missing and size alone decides.
            let title = get(&d, "kCGWindowName").and_then(|o| o.downcast::<NSString>().ok()).map(|s| s.to_string()).unwrap_or_default();
            if !title.is_empty() && !title.starts_with("GNOME") {
                return false;
            }
            let Some(b) = get(&d, "kCGWindowBounds").and_then(|o| o.downcast::<NSDictionary>().ok()) else { return false };
            let (w, h) = (num(b.objectForKey(&*NSString::from_str("Width"))), num(b.objectForKey(&*NSString::from_str("Height"))));
            let (Some(w), Some(h)) = (w, h) else { return false };
            // Full screen sits below the camera housing, so allow for that strip.
            return screens.iter().any(|(sw, sh)| (w - sw).abs() < 1.0 && h >= sh - 60.0);
        }
        false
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
            let front = RT.with(|r| r.borrow().enabled) && gnome_front();
            update_active(front);
        }
        let (swallow, out) = RT.with(|r| {
            let mut r = r.borrow_mut();
            let a = r.active;
            r.cap.event(a, e)
        });
        send(&out);
        if swallow { std::ptr::null_mut() } else { ev }
    }
}
