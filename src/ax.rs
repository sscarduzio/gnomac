//! Accessibility (AX): whether Gnomac is trusted, asking for it, and the desktop's window: its title, real macOS full screen.
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSURL};
use std::ffi::c_void;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> *mut c_void;
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> *mut c_void;
    fn AXUIElementCopyAttributeValue(el: *mut c_void, attr: *const c_void, out: *mut *mut c_void) -> i32;
    fn AXUIElementSetMessagingTimeout(el: *mut c_void, seconds: f32) -> i32;
    fn AXUIElementSetAttributeValue(el: *mut c_void, attr: *const c_void, value: *const c_void) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: *const c_void;
    static kCFBooleanFalse: *const c_void;
    fn CFArrayGetCount(a: *const c_void) -> isize;
    fn CFArrayGetValueAtIndex(a: *const c_void, i: isize) -> *mut c_void;
    fn CFRelease(o: *const c_void);
}
/// OrbStack's window host for Linux GUI apps
pub const LINUX_APPS: &str = "dev.kdrag0n.MacVirt.wayland-host";

pub fn is_linux_apps(a: &NSRunningApplication) -> bool {
    a.bundleIdentifier().is_some_and(|b| b.to_string() == LINUX_APPS)
}

pub fn linux_front() -> bool {
    NSWorkspace::sharedWorkspace().frontmostApplication().is_some_and(|a| is_linux_apps(&a))
}

/// The numbers of Linux Apps' windows, on any Space (no permission needed): the desktop opened or closed if they changed.
pub fn linux_windows() -> Vec<i64> {
    let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(LINUX_APPS));
    let Some(pid) = apps.firstObject().map(|a| i64::from(a.processIdentifier())) else { return vec![] };
    // kCGWindowListExcludeDesktopElements
    let list: Option<Retained<NSArray<NSDictionary<NSString, AnyObject>>>> = unsafe { Retained::from_raw(CGWindowListCopyWindowInfo(16, 0).cast()) };
    let num = |d: &NSDictionary<NSString, AnyObject>, k: &str| d.objectForKey(&NSString::from_str(k))?.downcast::<NSNumber>().ok().map(|n| n.longLongValue());
    let ours = |d: &NSDictionary<NSString, AnyObject>| num(d, "kCGWindowOwnerPID") == Some(pid) && num(d, "kCGWindowLayer") == Some(0); // no menus
    let mut n: Vec<i64> = list.iter().flat_map(|l| l.iter()).filter(|d| ours(d)).filter_map(|d| num(&d, "kCGWindowNumber")).collect();
    n.sort_unstable(); // else in the order they lie on each other
    n
}

/// An attribute of an accessibility element: the caller releases it. Err: the accessibility error.
unsafe fn copy(el: *mut c_void, name: &str) -> Result<*mut c_void, i32> {
    let name = NSString::from_str(name);
    let mut out = std::ptr::null_mut();
    match unsafe { AXUIElementCopyAttributeValue(el, (&raw const *name).cast(), &mut out) } {
        0 if !out.is_null() => Ok(out),
        e => Err(e),
    }
}

unsafe fn title(window: *mut c_void) -> Option<String> {
    unsafe {
        let t = copy(window, "AXTitle").ok()?;
        let s = (*t.cast::<NSString>()).to_string();
        CFRelease(t);
        Some(s)
    }
}

/// The title of the app's focused window (needs no Screen Recording permission, unlike CGWindowList).
pub fn focused_title(pid: i32) -> Option<String> {
    unsafe {
        let app = AXUIElementCreateApplication(pid);
        AXUIElementSetMessagingTimeout(app, 0.3); // asked while Cmd goes down: a hung app must not hold up the keyboard for 6 s
        let w = copy(app, "AXFocusedWindow");
        CFRelease(app);
        let w = w.ok()?;
        AXUIElementSetMessagingTimeout(w, 0.3);
        let t = title(w);
        CFRelease(w);
        t
    }
}

/// Real macOS full screen (its own Space) for the desktop's window, through Accessibility: OrbStack's own
/// full screen leaves a see-through title strip. `rule`: see Desktop::window_rule. `on` None toggles. Needs `trusted()`.
pub fn fullscreen(rule: &str, on: Option<bool>) -> Result<(), String> {
    let pid = NSWorkspace::sharedWorkspace()
        .runningApplications()
        .iter()
        .find(|a| is_linux_apps(a))
        .map(|a| a.processIdentifier())
        .ok_or("OrbStack's Linux Apps is not running")?;
    unsafe {
        let app = AXUIElementCreateApplication(pid);
        let list = copy(app, "AXWindows");
        CFRelease(app);
        let list = list.map_err(|e| format!("could not list OrbStack's windows (accessibility error {e})"))?;
        let mut r = Err("the desktop's window is not on screen".to_string());
        let windows: Vec<_> = (0..CFArrayGetCount(list)).map(|i| CFArrayGetValueAtIndex(list, i)).map(|w| (w, title(w).unwrap_or_default())).collect();
        // the one named after the machine before one with KWin's own title
        let ours = windows.iter().find(|w| w.1 == rule).or_else(|| windows.iter().find(|w| crate::provision::title_matches(rule, &w.1)));
        if let Some(&(w, _)) = ours {
            let now = copy(w, "AXFullScreen").is_ok_and(|v| {
                CFRelease(v); // a constant: comparing it stays valid
                v.cast_const() == kCFBooleanTrue
            });
            let name = NSString::from_str("AXFullScreen");
            let e = AXUIElementSetAttributeValue(w, (&raw const *name).cast(), if on.unwrap_or(!now) { kCFBooleanTrue } else { kCFBooleanFalse });
            r = if e == 0 { Ok(()) } else { Err(format!("macOS refused full screen (accessibility error {e})")) };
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
