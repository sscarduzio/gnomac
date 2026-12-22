//! Camera and microphone bridges. OrbStack has no camera passthrough, and its own microphone records silence
//! (it never asks macOS for mic access). So Gnomac captures with AVFoundation itself (src/capture.swift, linked
//! into this binary) and streams over TCP to <machine>.orb.local, where a user unit turns the stream into a
//! PipeWire camera ("Mac Camera") or source ("Mac Microphone"). Same process: macOS asks permission for Gnomac.
//! The capture lives as long as the app; the poller keeps it in line with the saved setting (`app::reconcile_bridges`).
use crate::orb::{self, Orb};
use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn gnomac_capture_start(kind: i32, host: *const std::ffi::c_char, port: u16, token: *const std::ffi::c_char);
    fn gnomac_capture_stop(kind: i32);
    fn gnomac_capture_state(kind: i32) -> i32;
}

/// Swift's messages (src/capture.swift) go to Gnomac's log.
#[unsafe(no_mangle)]
extern "C" fn gnomac_capture_log(line: *const std::ffi::c_char) {
    crate::app::log(&format!("capture: {}", unsafe { CStr::from_ptr(line) }.to_string_lossy()));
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
    // tests keep their settings apart from the user's (scripts/e2e.sh)
    std::env::var_os("GNOMAC_SUPPORT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(crate::app::mac_home()).join("Library/Application Support/gnomac"))
}

/// How a capture is doing: the numbers in src/capture.swift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Off,
    /// no answer from the machine's service yet
    Connecting,
    /// connected; the device is off until a Linux app asks
    Ready,
    InUse,
    /// macOS doesn't let Gnomac use the device
    Denied,
    NoDevice,
    /// the service hangs up on us again and again: wrong token
    Refused,
}

/// Asked by the poller: it waits while the device starts, which the main thread (it serves the event tap) must not.
pub fn state(kind: Kind) -> State {
    use State::*;
    let s = [Off, Connecting, Ready, InUse, Denied, NoDevice, Refused][unsafe { gnomac_capture_state(kind.id()) } as usize];
    LAST.lock().unwrap()[kind as usize] = s;
    s
}
static LAST: Mutex<[State; 2]> = Mutex::new([State::Off, State::Off]);

/// The answer the poller last got, for the window.
pub fn last_state(kind: Kind) -> State {
    LAST.lock().unwrap()[kind as usize]
}

/// The machine this process captures into. (Only the app ever does; the CLI just changes the setting.)
pub fn capturing(kind: Kind) -> Option<String> {
    let c = CAPTURING.lock().unwrap();
    c[kind as usize].clone()
}
static CAPTURING: Mutex<[Option<String>; 2]> = Mutex::new([None, None]);

/// Bridge tokens by machine, read once: later connections need no `orbctl run`.
static TOKENS: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

pub fn forget_token(machine: &str) {
    TOKENS.lock().unwrap().remove(machine);
}

/// The machine's bridge token (guest/sinkauth.py writes it when a bridge service first starts): every bridge
/// connection sends it first, since any OrbStack machine or container can reach the ports. Never boots the machine.
fn token(machine: &str) -> Result<String, String> {
    if let Some(t) = TOKENS.lock().unwrap().get(machine) {
        return Ok(t.clone());
    }
    let t = orb::require()?.peek(machine, &format!("cat ~/{TOKEN_PATH}"), orb::QUICK)?.trim().to_string();
    if t.is_empty() {
        return Err("no bridge token in the machine yet (run Repair)".into());
    }
    TOKENS.lock().unwrap().insert(machine.into(), t.clone());
    Ok(t)
}

/// Wait (5 s at most) for the service's "ok" after the token.
fn await_ack(s: &mut TcpStream) -> Result<(), String> {
    use std::io::Read;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let mut b = [0u8; 3];
    let r = s.read_exact(&mut b).map_err(|e| format!("no answer from the machine's helper ({e})"));
    s.set_read_timeout(None).ok();
    r?;
    if &b == b"ok\n" { Ok(()) } else { Err("the machine's helper refused the connection".into()) }
}

/// Connect to a bridge service in the machine: token sent, "ok" received. A failure may be an old token (a machine
/// made again under the same name): the next try reads it afresh.
pub fn dial(machine: &str, port: u16) -> Result<TcpStream, String> {
    use std::io::Write;
    let token = token(machine)?;
    let addr =
        std::net::ToSocketAddrs::to_socket_addrs(&(format!("{machine}.orb.local").as_str(), port)).map_err(|e| e.to_string())?.next().ok_or("no address")?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| e.to_string())?;
    s.set_nodelay(true).ok();
    let r = writeln!(s, "{token}").map_err(|e| e.to_string()).and_then(|_| await_ack(&mut s));
    r.inspect_err(|_| forget_token(machine))?;
    Ok(s)
}

/// When to try a connection again: at once for another machine, else after a pause that doubles with each failure.
pub struct Retry {
    machine: String,
    pause: Duration,
    at: Option<Instant>,
}

impl Retry {
    const FIRST: Duration = Duration::from_secs(1);
    pub const fn new() -> Self {
        Retry { machine: String::new(), pause: Self::FIRST, at: None }
    }
    pub fn due(&mut self, machine: &str) -> bool {
        if self.machine != machine {
            *self = Retry { machine: machine.into(), ..Self::new() };
        }
        self.at.is_none_or(|t| Instant::now() >= t)
    }
    pub fn failed(&mut self, most: Duration) {
        self.at = Some(Instant::now() + self.pause);
        self.pause = (self.pause * 2).min(most);
    }
}

/// Start capturing into the machine. macOS asks for camera/mic permission the first time.
pub fn capture(machine: &str, kind: Kind) {
    let Ok(token) = token(machine) else {
        return; // machine not running or bridges not set up: the poller tries again
    };
    let host = CString::new(format!("{machine}.orb.local")).unwrap_or_default();
    let token = CString::new(token).unwrap_or_default();
    CAPTURING.lock().unwrap()[kind as usize] = Some(machine.into());
    unsafe { gnomac_capture_start(kind.id(), host.as_ptr(), kind.port(), token.as_ptr()) }
}

/// Stop capturing; the guest unit stays as it is.
pub fn pause(kind: Kind) {
    if state(kind) == State::Refused
        && let Some(m) = capturing(kind)
    {
        forget_token(&m);
    }
    unsafe { gnomac_capture_stop(kind.id()) }
    CAPTURING.lock().unwrap()[kind as usize] = None;
}

/// The machine side: enabled units come back with the machine.
pub fn guest(o: &Orb, machine: &str, kind: Kind, on: bool) -> Result<(), String> {
    let verb = if on { "enable" } else { "disable" };
    o.peek(machine, &format!("systemctl --user {verb} --now {}", kind.unit()), orb::SLOW).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Mac side and the guest side agree on ports, the token's place, and the window title.
    #[test]
    fn mac_and_guest_agree() {
        use crate::provision::asset;
        for (unit, sink, port) in [("mac-camera", "cam-sink", CAMERA_PORT), ("mac-mic", "mic-sink", MIC_PORT), ("mac-keys", "key-sink", KEYS_PORT)] {
            let u = asset(&format!("units/{unit}.service"));
            assert!(u.contains(&format!("{}/{sink}.py {port}\n", crate::provision::GUEST_DIR)), "{unit}: {u}");
        }
        assert!(asset("kde/mac-clip.service").contains(&format!("clip-sink.py {CLIP_PORT}\n")));
        assert!(asset("sinkauth.py").contains(&format!("'~/{TOKEN_PATH}'")));
        assert!(asset("gnome-session.sh").contains(&format!("MDK_WINDOW_TITLE=\"{}$(hostname -s)\"", crate::app::WINDOW_TITLE)));
    }

    #[test]
    fn retries_back_off_and_start_over_for_another_machine() {
        let mut r = Retry::new();
        assert!(r.due("a"));
        r.failed(Duration::from_secs(3));
        r.failed(Duration::from_secs(3));
        assert!(!r.due("a") && r.pause == Duration::from_secs(3), "{:?}", r.pause);
        assert!(r.due("b") && r.pause == Retry::FIRST);
    }
}
