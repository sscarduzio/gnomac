//! Camera, microphone and passkey bridges. Passkeys: see guest/passkey-sink.py. OrbStack has no camera passthrough, and its own microphone records silence
//! (it never asks macOS for mic access). So Gnomac captures with AVFoundation itself (src/capture.swift, linked
//! into this binary) and gives it to the machine's helper (guest/mac-media.c), which dials in and is a PipeWire camera
//! ("Mac Camera") or source ("Mac Microphone") there. Same process: macOS asks permission for Gnomac.
//! The capture lives as long as the app; the poller keeps it in line with the saved setting (`app::reconcile_bridges`).
use crate::orb::{self, Orb};
use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn gnomac_capture_start(kind: i32, host: *const std::ffi::c_char, port: u16, token: *const std::ffi::c_char);
    fn gnomac_capture_stop(kind: i32);
    fn gnomac_capture_state(kind: i32) -> i32;
    fn gnomac_lan_denied(address: *const std::ffi::c_char, port: u16) -> bool;
}

/// Swift's messages (src/capture.swift) go to Gnomac's log.
#[unsafe(no_mangle)]
extern "C" fn gnomac_capture_log(line: *const std::ffi::c_char) {
    crate::app::log(&format!("capture: {}", unsafe { CStr::from_ptr(line) }.to_string_lossy()));
}

/// What the machine gets for a Bluetooth service's data: the UUID's 2 bytes and the advertisement, for a passkey one
/// (FIDO's 0xFFF9 and Google's older 0xFDE2, exactly 20 bytes). Nothing else the Mac hears leaves it.
fn passkey_frame(uuid: &str, data: &[u8]) -> Option<[u8; 22]> {
    let id: [u8; 2] = match uuid.to_ascii_uppercase().as_str() {
        "FFF9" | "0000FFF9-0000-1000-8000-00805F9B34FB" => [0xFF, 0xF9],
        "FDE2" | "0000FDE2-0000-1000-8000-00805F9B34FB" => [0xFD, 0xE2],
        _ => return None,
    };
    let data: &[u8; 20] = data.try_into().ok()?;
    let mut frame = [0; 22];
    frame[..2].copy_from_slice(&id);
    frame[2..].copy_from_slice(data);
    Some(frame)
}

/// For src/capture.swift. `out` holds 22 bytes.
#[unsafe(no_mangle)]
extern "C" fn gnomac_passkey_frame(uuid: *const std::ffi::c_char, data: *const u8, len: usize, out: *mut u8) -> bool {
    if data.is_null() {
        return false;
    }
    let (uuid, data) = unsafe { (CStr::from_ptr(uuid).to_string_lossy(), std::slice::from_raw_parts(data, len)) };
    let Some(f) = passkey_frame(&uuid, data) else { return false };
    unsafe { out.copy_from_nonoverlapping(f.as_ptr(), f.len()) };
    true
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Camera,
    Mic,
    Passkey,
}

/// Where Gnomac waits for the machine's camera and microphone helpers, on the Mac's 127.0.0.1 only.
pub const MEDIA_PORT: u16 = 5610;
/// TCP ports of the guest's other bridge services (their units pass the same number; a test checks).
pub const KEYS_PORT: u16 = 5602;
pub const CLIP_PORT: u16 = 5603;
pub const PASSKEY_PORT: u16 = 5604;
/// The bridges' shared secret in the machine, relative to the user's home (guest/sinkauth.py makes it).
pub const TOKEN_PATH: &str = ".config/gnomac/bridge.token";

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Camera, Kind::Mic, Kind::Passkey];
    fn id(self) -> i32 {
        self as i32
    }
    fn port(self) -> u16 {
        match self {
            Kind::Camera | Kind::Mic => MEDIA_PORT,
            Kind::Passkey => PASSKEY_PORT,
        }
    }
    pub fn unit(self) -> &'static str {
        match self {
            Kind::Camera => "mac-camera",
            Kind::Mic => "mac-mic",
            Kind::Passkey => "mac-passkey",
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
    /// none connected; for passkeys: the Mac's Bluetooth is off
    NoDevice,
    /// the service hangs up on us again and again: wrong token
    Refused,
    /// macOS keeps Gnomac off the local network, where the machine is (src/capture.swift doesn't know this one)
    NoLan,
}

/// What to say then: in the window and the log. macOS can also refuse an app that is on in that list, when several copies of it are on the Mac.
pub const LAN_DENIED: &str = "macOS doesn't let Gnomac reach Linux over the local network. Allow it in System Settings → Privacy & Security → Local Network \
     (already on there? Turn it off and on).";
/// The address macOS last refused, until it lets Gnomac through.
static NO_LAN: Mutex<Option<SocketAddr>> = Mutex::new(None);

/// Is macOS known to keep Gnomac off the local network?
pub fn lan_denied() -> bool {
    NO_LAN.lock().unwrap().is_some()
}

fn set_lan_denied(at: Option<SocketAddr>) {
    let before = std::mem::replace(&mut *NO_LAN.lock().unwrap(), at);
    if before.is_some() != at.is_some() {
        crate::app::log(if at.is_some() { LAN_DENIED } else { "local network: allowed" });
    }
}

fn address(machine: &str, port: u16) -> Result<SocketAddr, String> {
    (format!("{machine}.orb.local").as_str(), port).to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("no address".into())
}

fn ask_lan(addr: SocketAddr) {
    let ip = CString::new(addr.ip().to_string()).unwrap_or_default();
    set_lan_denied(unsafe { gnomac_lan_denied(ip.as_ptr(), addr.port()) }.then_some(addr));
}

/// Asked by the poller every few seconds: does macOS still refuse, or is it why a capture can't connect?
pub fn watch_lan() {
    let refused = *NO_LAN.lock().unwrap();
    // camera and microphone don't cross the local network
    let passkey = || address(&capturing(Kind::Passkey)?, PASSKEY_PORT).ok();
    let waiting = || if last_state(Kind::Passkey) == State::Connecting { passkey() } else { None };
    if let Some(a) = refused.or_else(waiting) {
        ask_lan(a);
    }
}

/// Asked by the poller: it waits while the device starts, which the main thread (it serves the event tap) must not.
pub fn state(kind: Kind) -> State {
    use State::*;
    let mut s = [Off, Connecting, Ready, InUse, Denied, NoDevice, Refused][unsafe { gnomac_capture_state(kind.id()) } as usize];
    if kind == Kind::Passkey && s == Connecting && lan_denied() {
        s = NoLan;
    }
    LAST.lock().unwrap()[kind as usize] = s;
    s
}
static LAST: Mutex<[State; 3]> = Mutex::new([State::Off; 3]);

/// The answer the poller last got, for the window.
pub fn last_state(kind: Kind) -> State {
    LAST.lock().unwrap()[kind as usize]
}

/// The machine this process captures into. (Only the app ever does; the CLI just changes the setting.)
pub fn capturing(kind: Kind) -> Option<String> {
    let c = CAPTURING.lock().unwrap();
    c[kind as usize].clone()
}
static CAPTURING: Mutex<[Option<String>; 3]> = Mutex::new([None, None, None]);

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
    let addr = address(machine, port)?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| {
        if e.kind() == std::io::ErrorKind::HostUnreachable {
            ask_lan(addr);
            if lan_denied() {
                return LAN_DENIED.into();
            }
        }
        e.to_string()
    })?;
    set_lan_denied(None);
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

/// Is Chrome open in the machine? (It looks for Bluetooth only when it starts.)
pub fn chrome_runs(o: &Orb, machine: &str) -> bool {
    o.peek(machine, "pgrep -cxu $(id -u) chrome || true", orb::QUICK).is_ok_and(|n| n.trim() != "0")
}

/// Mac Camera was switched from off to on: if the desktop keeps a "no" about Chrome and the camera, it asks again
/// (guest/chrome-camera.py). Not worth failing the switch for.
pub fn ask_again(o: &Orb, machine: &str) {
    let _ = o.peek(machine, &format!("python3 {}/chrome-camera.py ask-again", crate::provision::GUEST_DIR), orb::QUICK);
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
        for (unit, sink, port) in [("mac-keys", "key-sink", KEYS_PORT), ("mac-passkey", "passkey-sink", PASSKEY_PORT)] {
            let u = asset(&format!("units/{unit}.service"));
            assert!(u.contains(&format!("{}/{sink}.py {port}\n", crate::provision::GUEST_DIR)), "{unit}: {u}");
        }
        for what in ["camera", "mic"] {
            let u = asset(&format!("units/mac-{what}.service"));
            assert!(u.contains(&format!("GNOMAC_PORT={MEDIA_PORT}\n")) && u.contains(&format!("{}/mac-media {what} ", crate::provision::GUEST_DIR)), "{u}");
        }
        assert!(asset("kde/mac-clip.service").contains(&format!("clip-sink.py {CLIP_PORT}\n")));
        assert!(asset("sinkauth.py").contains(&format!("'~/{TOKEN_PATH}'")));
        assert!(asset("gnome-session.sh").contains(&format!("MDK_WINDOW_TITLE=\"{}$(hostname -s)\"", crate::app::WINDOW_TITLE)));
    }

    #[test]
    fn only_passkey_advertisements_leave_the_mac() {
        let ad: Vec<u8> = (1..=20).collect();
        assert_eq!(passkey_frame("FFF9", &ad).unwrap()[..3], [0xFF, 0xF9, 1]);
        assert_eq!(passkey_frame("0000fde2-0000-1000-8000-00805f9b34fb", &ad).unwrap()[21], 20);
        assert!(passkey_frame("FFF9", &ad[1..]).is_none() && passkey_frame("FFF9", &[0; 21]).is_none() && passkey_frame("FFF9", &[]).is_none());
        assert!(passkey_frame("FEAA", &ad).is_none() && passkey_frame("0000FFF9-0000-1000-8000-000000000000", &ad).is_none());
    }

    /// The question itself works (a "no" can't be made here: it takes the Mac's settings), and an allowed address isn't called forbidden.
    #[test]
    fn an_allowed_address_is_not_called_forbidden() {
        ask_lan("127.0.0.1:9".parse().unwrap());
        assert!(!lan_denied());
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
