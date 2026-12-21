//! Camera and microphone bridges. OrbStack has no camera passthrough, and its own microphone records silence
//! (it never asks macOS for mic access). So Gnomac captures with AVFoundation itself (src/capture.swift, linked
//! into this binary) and streams over TCP to <machine>.orb.local, where a user unit turns the stream into a
//! PipeWire camera ("Mac Camera") or source ("Mac Microphone"). Same process: macOS asks permission for Gnomac.
//! The capture lives as long as the app; the poller keeps it in line with the saved setting (`app::reconcile_bridges`).
use crate::orb::Orb;
use std::ffi::CString;
use std::path::PathBuf;

unsafe extern "C" {
    fn gnomac_capture_start(kind: i32, host: *const std::ffi::c_char, port: u16, token: *const std::ffi::c_char);
    fn gnomac_capture_stop(kind: i32);
    fn gnomac_capture_running(kind: i32) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Camera,
    Mic,
}

/// TCP ports of the guest's bridge services (their units pass the same number; a test checks).
pub const CAMERA_PORT: u16 = 5600;
pub const MIC_PORT: u16 = 5601;
pub const KEYS_PORT: u16 = 5602;
pub const CLIP_PORT: u16 = 5603;
/// The bridges' shared secret in the machine, relative to the user's home (guest/sinkauth.py makes it).
pub const TOKEN_PATH: &str = ".config/gnomac/bridge.token";

impl Kind {
    fn id(self) -> i32 {
        self as i32
    }
    fn port(self) -> u16 {
        match self {
            Kind::Camera => CAMERA_PORT,
            Kind::Mic => MIC_PORT,
        }
    }
    pub fn unit(self) -> &'static str {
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

/// The machine's bridge token (guest/sinkauth.py writes it when a bridge service first starts): every bridge
/// connection sends it first, since any OrbStack machine or container can reach the ports.
pub fn token(o: &Orb, machine: &str) -> Result<String, String> {
    let t = o.script(machine, &format!("cat ~/{TOKEN_PATH}"), &mut |_| {})?.trim().to_string();
    if t.is_empty() { Err("no bridge token in the machine yet (run Repair)".into()) } else { Ok(t) }
}

/// Wait (5 s at most) for the service's "ok" after the token.
pub fn await_ack(s: &mut std::net::TcpStream) -> Result<(), String> {
    use std::io::Read;
    s.set_read_timeout(Some(std::time::Duration::from_secs(5))).ok();
    let mut b = [0u8; 3];
    let r = s.read_exact(&mut b).map_err(|e| format!("no answer from the machine's helper ({e})"));
    s.set_read_timeout(None).ok();
    r?;
    if &b == b"ok\n" { Ok(()) } else { Err("the machine's helper refused the connection".into()) }
}

/// Connect to a bridge service in the machine: token sent, "ok" received.
pub fn dial(machine: &str, port: u16, token: &str) -> Result<std::net::TcpStream, String> {
    use std::io::Write;
    let addr = std::net::ToSocketAddrs::to_socket_addrs(&(format!("{machine}.orb.local").as_str(), port))
        .map_err(|e| e.to_string())?
        .next()
        .ok_or("no address")?;
    let mut s = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(2)).map_err(|e| e.to_string())?;
    s.set_nodelay(true).ok();
    writeln!(s, "{token}").map_err(|e| e.to_string())?;
    await_ack(&mut s)?;
    Ok(s)
}

/// Start capturing into the machine. macOS asks for camera/mic permission the first time.
pub fn capture(machine: &str, kind: Kind) {
    let Some(token) = crate::orb::detect_orb().and_then(|o| token(&o, machine).ok()) else {
        return; // machine not running or bridges not set up: the poller tries again
    };
    let host = CString::new(format!("{machine}.orb.local")).unwrap_or_default();
    let token = CString::new(token).unwrap_or_default();
    unsafe { gnomac_capture_start(kind.id(), host.as_ptr(), kind.port(), token.as_ptr()) }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The Mac side and the guest side agree on ports, the token's place, and the window title.
    #[test]
    fn mac_and_guest_agree() {
        let asset = |p: &str| crate::provision::ASSETS.iter().find(|(a, _)| *a == p).unwrap().1;
        for (unit, sink, port) in [("mac-camera", "cam-sink", CAMERA_PORT), ("mac-mic", "mic-sink", MIC_PORT), ("mac-keys", "key-sink", KEYS_PORT)] {
            let u = asset(&format!("units/{unit}.service"));
            assert!(u.contains(&format!("{}/{sink}.py {port}\n", crate::provision::GUEST_DIR)), "{unit}: {u}");
        }
        for unit in ["mac-keys", "mac-clip"] {
            let port = if unit == "mac-keys" { KEYS_PORT } else { CLIP_PORT };
            assert!(asset(&format!("kde/{unit}.service")).contains(&format!("-sink.py {port}\n")), "kde/{unit}");
        }
        assert!(asset("sinkauth.py").contains(&format!("'~/{TOKEN_PATH}'")));
        assert!(asset("gnome-session.sh").contains(&format!("MDK_WINDOW_TITLE=\"{}$(hostname -s)\"", crate::app::WINDOW_TITLE)));
    }
}
