//! Accessibility (AX): whether Gnomac is trusted, asking for it, and real macOS full screen for GNOME's window.
use objc2::rc::Retained;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
use std::ffi::c_void;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> *mut c_void;
    fn AXUIElementCopyAttributeValue(el: *mut c_void, attr: *const c_void, out: *mut *mut c_void) -> i32;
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

/// Real macOS full screen (its own Space) for the GNOME window, through Accessibility: OrbStack's own
/// full screen leaves a see-through title strip. `on` None toggles. Needs `trusted()`.
pub fn fullscreen(title: &str, on: Option<bool>) -> Result<(), String> {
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
            let matches = crate::provision::title_matches(title, &(*t.cast::<NSString>()).to_string());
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
