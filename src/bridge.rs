//! Camera and microphone bridges. OrbStack has no camera passthrough, and its own microphone records silence
//! (it never asks macOS for mic access). So Gnomac captures with AVFoundation itself (src/capture.swift, linked
//! into this binary) and streams over TCP to <machine>.orb.local, where a user unit turns the stream into a
//! PipeWire camera ("Mac Camera") or source ("Mac Microphone"). Same process: macOS asks permission for Gnomac.
//! The capture lives as long as the app; the poller keeps it in line with the saved setting (`app::reconcile_bridges`).
use crate::orb::Orb;
use std::ffi::CString;
use std::path::PathBuf;

unsafe extern "C" {
    fn gnomac_capture_start(kind: i32, host: *const std::ffi::c_char, port: u16);
    fn gnomac_capture_stop(kind: i32);
    fn gnomac_capture_running(kind: i32) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Camera,
    Mic,
}

impl Kind {
    fn id(self) -> i32 {
        self as i32
    }
    fn port(self) -> u16 {
        match self {
            Kind::Camera => 5600,
            Kind::Mic => 5601,
        }
    }
    fn unit(self) -> &'static str {
        match self {
            Kind::Camera => "mac-camera",
            Kind::Mic => "mac-mic",
        }
    }
}

pub fn support_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/Application Support/gnomac")
}

/// Is this process capturing? (Only the app ever is; the CLI just changes the setting.)
pub fn running(kind: Kind) -> bool {
    unsafe { gnomac_capture_running(kind.id()) }
}

/// Start capturing into the machine. macOS asks for camera/mic permission the first time.
pub fn capture(machine: &str, kind: Kind) {
    let host = CString::new(format!("{machine}.orb.local")).unwrap_or_default();
    unsafe { gnomac_capture_start(kind.id(), host.as_ptr(), kind.port()) }
}

/// Stop capturing; the guest unit stays as it is.
pub fn pause(kind: Kind) {
    unsafe { gnomac_capture_stop(kind.id()) }
}

/// The machine side: enabled units come back with the machine.
pub fn guest(orb: &Orb, machine: &str, kind: Kind, on: bool) -> Result<(), String> {
    let verb = if on { "enable" } else { "disable" };
    orb.script(machine, &format!("systemctl --user {verb} --now {}", kind.unit()), &mut |_| {}).map(drop)
}
