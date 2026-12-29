//! The Mac's keyboard layout for Linux: an xkb symbols file made from what macOS itself says each key types (UCKeyTranslate), so
//! that every layout works, those the user made too. Linux's own "mac" variants differ from the Mac's (Finnish Shift-4 is € here).
//! As in those, the left Option key stays Linux's Alt, and the right one types the symbols.

use objc2_foundation::{NSData, NSDictionary, NSNumber, NSString};
use std::ffi::c_void;
use std::process::Command;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyInputSourceID: &'static NSString;
    static kTISPropertyLocalizedName: &'static NSString;
    static kTISPropertyUnicodeKeyLayoutData: &'static NSString;
    static kTISNotifySelectedKeyboardInputSourceChanged: &'static NSString;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *const c_void;
    fn TISCreateInputSourceList(filter: *const c_void, all: u8) -> *const c_void;
    fn TISGetInputSourceProperty(source: *const c_void, key: &NSString) -> *const c_void;
    fn CFArrayGetCount(a: *const c_void) -> isize;
    fn CFArrayGetValueAtIndex(a: *const c_void, i: isize) -> *const c_void;
    fn LMGetKbdType() -> u8;
    fn KBGetLayoutType(kind: i16) -> u32;
    #[allow(clippy::too_many_arguments)]
    fn UCKeyTranslate(
        layout: *const u8,
        key: u16,
        action: u16,
        mods: u32,
        kind: u32,
        opts: u32,
        dead: &mut u32,
        max: usize,
        n: &mut usize,
        out: *mut u16,
    ) -> i32;
    fn CFNotificationCenterGetDistributedCenter() -> *const c_void;
    fn CFNotificationCenterAddObserver(center: *const c_void, me: *const c_void, call: extern "C" fn(), name: *const NSString, of: *const c_void, now: isize);
    fn CFRunLoopRun();
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
}

/// macOS lets Gnomac have the shortcuts it keeps for itself: the Accessibility permission, the engine's too.
pub fn allowed() -> bool {
    unsafe { AXIsProcessTrusted() }
}

/// Asks macOS to list Gnomac under Accessibility and opens that page. The user decides there.
pub fn ask_permission() {
    let opts = NSDictionary::from_slices(&[&*NSString::from_str("AXTrustedCheckOptionPrompt")], &[&*NSNumber::new_bool(true)]);
    unsafe { AXIsProcessTrustedWithOptions((&raw const *opts).cast()) };
    crate::app::open(["x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"]);
}

/// Mac key codes and xkb's names for the same places. ` and the key beside the left Shift are not in here: see `symbols`.
const ROWS: [(&str, &[u16]); 4] = [
    ("AE", &[18, 19, 20, 21, 23, 22, 26, 28, 25, 29, 27, 24]),
    ("AD", &[12, 13, 14, 15, 17, 16, 32, 34, 31, 35, 33, 30]),
    ("AC", &[0, 1, 2, 3, 5, 4, 38, 40, 37, 41, 39]),
    ("AB", &[6, 7, 8, 9, 11, 45, 46, 43, 47, 44]),
];

/// An accent as the Mac shows it when it stands alone -> xkb's dead key.
fn dead(c: char) -> Option<&'static str> {
    Some(match c {
        '´' | '΄' => "dead_acute",
        '`' => "dead_grave",
        '^' | 'ˆ' => "dead_circumflex",
        '~' | '˜' => "dead_tilde",
        '¨' => "dead_diaeresis",
        'ˇ' => "dead_caron",
        '¸' => "dead_cedilla",
        '˛' => "dead_ogonek",
        '˘' => "dead_breve",
        '˙' => "dead_abovedot",
        '˚' | '°' => "dead_abovering",
        '˝' => "dead_doubleacute",
        '¯' | 'ˉ' => "dead_macron",
        _ => return None,
    })
}

/// The same by one of the letters it makes, for layouts whose accents stand alone as ' " , or -.
const MAKES: [(char, &str); 12] = [
    ('á', "dead_acute"),
    ('à', "dead_grave"),
    ('â', "dead_circumflex"),
    ('ã', "dead_tilde"),
    ('ä', "dead_diaeresis"),
    ('ě', "dead_caron"),
    ('ç', "dead_cedilla"),
    ('ą', "dead_ogonek"),
    ('ă', "dead_breve"),
    ('ż', "dead_abovedot"),
    ('ő', "dead_doubleacute"),
    ('ā', "dead_macron"),
];

/// What a key types: xkb's name for it, or VoidSymbol: nothing. Several characters at once are more than xkb can say.
fn symbol(layout: *const u8, key: u16, mods: u32, kind: u32) -> String {
    let press = |key: u16, mods: u32, state: &mut u32| {
        let (mut n, mut out) = (0, [0u16; 8]);
        unsafe { UCKeyTranslate(layout, key, 0, mods, kind, 0, state, out.len(), &mut n, out.as_mut_ptr()) };
        let text = String::from_utf16_lossy(&out[..n]);
        let mut c = text.chars();
        c.next().filter(|x| c.next().is_none() && !x.is_control())
    };
    let mut state = 0;
    let c = press(key, mods, &mut state);
    if state != 0 {
        const SPACE: u16 = 49;
        let made: Vec<_> = ROWS.iter().flat_map(|r| r.1).filter_map(|k| press(*k, 0, &mut state.clone())).collect();
        let by_letter = MAKES.iter().find(|m| made.contains(&m.0)).map(|m| m.1);
        let c = press(SPACE, 0, &mut state);
        return c.and_then(|c| dead(c).or(by_letter).map(String::from).or(Some(format!("U{:04X}", c as u32)))).unwrap_or("VoidSymbol".into());
    }
    match c {
        None => "VoidSymbol".into(),
        // the names that X11's tables of accents know Greek letters by
        Some(c @ ('Α'..='Ρ' | 'Τ'..='Ω' | 'α'..='ρ' | 'τ'..='ω')) => format!("0x{:x}", c as u32 - 0x390 + 0x7c0),
        Some(c) => format!("U{:04X}", c as u32),
    }
}

/// The layout's name and its xkb symbols. Only for a process's main thread: macOS may end any other that asks.
/// (GNOMAC_LAYOUT: another layout than the user's, for tests, as in com.apple.keylayout.Finnish)
pub fn symbols() -> Option<(String, String)> {
    unsafe {
        let source = match std::env::var("GNOMAC_LAYOUT") {
            Ok(id) => {
                let filter = NSDictionary::from_slices(&[kTISPropertyInputSourceID], &[&*NSString::from_str(&id)]);
                let list = TISCreateInputSourceList((&raw const *filter).cast(), 1);
                (!list.is_null() && CFArrayGetCount(list) > 0).then(|| CFArrayGetValueAtIndex(list, 0))?
            }
            Err(_) => TISCopyCurrentKeyboardLayoutInputSource(),
        };
        if source.is_null() {
            return None;
        }
        let name = TISGetInputSourceProperty(source, kTISPropertyLocalizedName).cast::<NSString>().as_ref()?.to_string();
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData).cast::<NSData>().as_ref()?.to_vec();
        let kind = LMGetKbdType();
        // European (ISO) keyboards have one more key, and the Mac's codes for it and for the one left of 1 the other way round
        let (left_of_1, by_shift) = if KBGetLayoutType(kind.into()) == u32::from_be_bytes(*b"ISO ") { (10, 50) } else { (50, 10) };
        let rows = ROWS.iter().flat_map(|(row, keys)| keys.iter().enumerate().map(move |(i, k)| (format!("{row}{:02}", i + 1), *k)));
        let more = [("TLDE", left_of_1), ("BKSL", 42), ("LSGT", by_shift), ("SPCE", 49)].map(|(n, k)| (n.to_string(), k));
        let typed = |key, mods| symbol(data.as_ptr(), key, mods, kind.into());
        let plain: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || " .-".contains(*c)).collect();
        let mut text = format!("default xkb_symbols \"mac\" {{\nname[Group1] = \"{plain} (Mac)\";\n");
        for (place, key) in rows.chain(more) {
            // plain, Shift, Option, Shift and Option
            text += &format!("key <{place}> {{ [ {} ] }};\n", [0, 2, 8, 10].map(|m| typed(key, m)).join(", "));
        }
        if typed(65, 0) == "U002C" {
            text += "include \"kpdl(comma)\"\n";
        }
        text += "include \"level3(ralt_switch)\"\n};\n";
        Some((name, text))
    }
}

/// The same from a process of its own (`gnomac keys`), for any thread.
pub fn current() -> Option<(String, String)> {
    if cfg!(test) {
        return None; // the tests' own program has no such command
    }
    let out = Command::new(std::env::current_exe().ok()?).arg("keys").output().ok()?;
    let (name, text) = std::str::from_utf8(&out.stdout).ok()?.split_once('\n')?;
    out.status.success().then(|| (name.into(), text.into()))
}

/// Never returns: `call` runs on this, the main thread, each time another layout is chosen on the Mac.
pub fn watch(call: extern "C" fn()) -> ! {
    const DELIVER_IMMEDIATELY: isize = 4;
    // a test's layout changes when the test says so, not when the user's does
    let test = std::env::var_os("GNOMAC_LAYOUT").map(|_| NSString::from_str("dev.gnomac.test.layout"));
    unsafe {
        CFNotificationCenterAddObserver(
            CFNotificationCenterGetDistributedCenter(),
            std::ptr::null(),
            call,
            test.as_deref().unwrap_or(kTISNotifySelectedKeyboardInputSourceChanged),
            std::ptr::null(),
            DELIVER_IMMEDIATELY,
        );
        loop {
            CFRunLoopRun();
        }
    }
}
