/// Control-Option-Command-F from anywhere, GNOME's window included. A Carbon hot key is delivered only to the app
/// that registered it and needs no permission (no event tap).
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
