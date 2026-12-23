/// The two keys that must work while Linux is in front. Control-Option-Command-F from anywhere, GNOME's window included, and
/// Control-Command-Q (`lock_key`). A Carbon hot key is delivered only to the app that registered it and needs no permission (no event tap).
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSMenuItem;
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_void};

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
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
    fn GetEventParameter(ev: *mut c_void, name: u32, ty: u32, out_ty: *mut u32, size: usize, out_size: *mut usize, out: *mut c_void) -> i32;
}
unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void;
}
thread_local!(static ITEM: RefCell<Option<(Retained<AnyObject>, Retained<NSMenuItem>)>> = const { RefCell::new(None) });

/// macOS's own way to lock the screen at once (private; its Lock Screen menu item has no public counterpart). None: macOS dropped it.
fn locker() -> Option<extern "C" fn()> {
    let f =
        unsafe { dlsym(dlopen(c"/System/Library/PrivateFrameworks/login.framework/Versions/Current/login".as_ptr(), 1), c"SACLockScreenImmediate".as_ptr()) };
    (!f.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, extern "C" fn()>(f) })
}

/// Control-Command-Q while a Linux window is in front: macOS's own shortcuts can be off there (seen after clicks into Plasma's
/// window, not when it was only opened; what does it is not known), and then the Mac could not be locked.
/// Anywhere else the key stays macOS's own. Without `locker` nothing is taken.
/// ponytail: the Q of a US keyboard's place, as F above; look the key up in the layout if someone with a French one asks.
pub fn lock_key(linux_front: bool, log: fn(&str)) {
    thread_local!(static KEY: Cell<*mut c_void> = const { Cell::new(std::ptr::null_mut()) });
    let k = KEY.get();
    if linux_front == !k.is_null() || linux_front && locker().is_none() {
        return;
    }
    if linux_front {
        let mut h = std::ptr::null_mut();
        const MODS: u32 = 0x100 | 0x1000; // cmdKey | controlKey
        if unsafe { RegisterEventHotKey(12, MODS, HotKeyId(OURS, LOCK), GetApplicationEventTarget(), 0, &mut h) } == 0 {
            KEY.set(h);
            log("lock key: Gnomac's, a Linux window is in front");
        }
    } else {
        unsafe { UnregisterEventHotKey(k) };
        KEY.set(std::ptr::null_mut());
        log("lock key: macOS's own");
    }
}

const OURS: u32 = u32::from_be_bytes(*b"gnmc");
const LOCK: u32 = 2;

extern "C" fn pressed(_: *mut c_void, ev: *mut c_void, _: *mut c_void) -> i32 {
    let mut id = HotKeyId(0, 0);
    let (name, ty) = (u32::from_be_bytes(*b"----"), u32::from_be_bytes(*b"hkid")); // kEventParamDirectObject, typeEventHotKeyID
    unsafe { GetEventParameter(ev, name, ty, std::ptr::null_mut(), size_of::<HotKeyId>(), std::ptr::null_mut(), (&raw mut id).cast()) };
    if id.1 == LOCK {
        if let Some(lock) = locker() {
            lock();
        }
        return 0;
    }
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
        if RegisterEventHotKey(KEY_F, MODS, HotKeyId(OURS, 1), t, 0, &mut h) != 0 {
            eprintln!("gnomac: Control-Option-Command-F is taken by another app; use the menu instead");
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn macos_still_has_its_lock_call() {
        assert!(super::locker().is_some()); // not called: it would lock this Mac
    }
}
