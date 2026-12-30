//! Phone passkeys, and Linux asking for a page of Gnomac. (Camera, microphone and clipboard are the engine's.)
//! Passkeys: Chrome in Linux offers "Use a phone or tablet", and the Mac's Bluetooth (src/bluetooth.swift) hears that phone for it.
//! guest/passkey-sink.py stands in for Linux's Bluetooth. The two talk over the stdin and stdout of an ssh command, so nothing
//! listens on the Mac and no port is open in Linux. The poller keeps it in line with the saved setting (`app::reconcile_passkeys`).
use crate::chrome;
use crate::vm::{self, Vm};
use std::ffi::CStr;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

unsafe extern "C" {
    fn gnomac_bluetooth(on: bool); // on: says how it stands through gnomac_bluetooth_is; macOS asks for permission the first time
    fn gnomac_bluetooth_listen(on: bool);
}

pub fn support_dir() -> PathBuf {
    // tests keep their settings apart from the user's (scripts/e2e.sh)
    std::env::var_os("GNOMAC_SUPPORT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(crate::app::mac_home()).join("Library/Application Support/gnomac"))
}

/// What Linux gets for a Bluetooth service's data: the UUID's 2 bytes and the advertisement, for a passkey one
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Off,
    /// no answer from Linux yet, or macOS is asking about Bluetooth
    Connecting,
    /// connected; the Mac doesn't listen until Chrome asks
    Ready,
    InUse,
    /// macOS doesn't let Gnomac use Bluetooth
    Denied,
    /// Bluetooth is off
    NoBluetooth,
}

/// A machine whose Chrome may hear the phone.
struct Link {
    machine: String,
    /// tells it from an earlier one of the same machine
    id: u32,
    /// the connection, and how it is doing
    ssh: Option<Child>,
    linux: State,
}

struct Passkeys {
    /// Ready: on. Linux hears of an adapter only then
    bluetooth: State,
    links: Vec<Link>,
    made: u32,
}
static PASSKEYS: Mutex<Passkeys> = Mutex::new(Passkeys { bluetooth: State::Connecting, links: vec![], made: 0 });
static CHANGED: Condvar = Condvar::new();

fn passkeys() -> MutexGuard<'static, Passkeys> {
    PASSKEYS.lock().unwrap_or_else(|e| e.into_inner())
}

impl Passkeys {
    fn link(&mut self, id: u32) -> Option<&mut Link> {
        self.links.iter_mut().find(|l| l.id == id)
    }
    /// Those whose Chrome looks for a phone.
    fn searching(&mut self) -> impl Iterator<Item = &mut Link> {
        self.links.iter_mut().filter(|l| l.linux == State::InUse)
    }
    /// The Mac listens while Chrome looks for a phone in any of them.
    fn listen(&mut self) {
        unsafe { gnomac_bluetooth_listen(self.searching().next().is_some()) };
    }
    fn pass_on(&mut self, frame: &[u8]) {
        for l in self.searching() {
            if let Some(to_linux) = l.ssh.as_mut().and_then(|c| c.stdin.as_mut()) {
                let _ = to_linux.write_all(frame);
            }
        }
    }
    /// A thread of its own connects it, again and again until it is dropped.
    fn add(&mut self, machine: &str) {
        self.made += 1;
        let (machine, id) = (machine.to_string(), self.made);
        self.links.push(Link { machine: machine.clone(), id, ssh: None, linux: State::Connecting });
        std::thread::spawn(move || {
            loop {
                let mut p = CHANGED.wait_while(passkeys(), |p| p.bluetooth != State::Ready && p.link(id).is_some()).unwrap_or_else(|e| e.into_inner());
                if p.link(id).is_none() {
                    return;
                }
                drop(p);
                let _ = serve(&machine, id); // Linux is off or still starting: again
                std::thread::sleep(Duration::from_secs(1));
            }
        });
    }
}

/// The thread that reads from it notices.
fn hang_up(ssh: &mut Option<Child>) {
    if let Some(c) = ssh {
        let _ = c.kill();
        let _ = c.wait();
    }
}

/// How passkeys are doing in this machine, for the window.
pub fn state(machine: &str) -> State {
    let p = passkeys();
    match (p.links.iter().find(|l| l.machine == machine), p.bluetooth) {
        (None, _) => State::Off,
        (Some(l), State::Ready) => l.linux,
        (_, no) => no,
    }
}

/// Let Chrome in this machine hear the phone, or not.
pub fn connect(machine: &str, on: bool) {
    let mut p = passkeys();
    let there = p.links.iter().position(|l| l.machine == machine);
    let was = p.links.len();
    match there {
        None if on => p.add(machine),
        Some(i) if !on => {
            hang_up(&mut p.links.remove(i).ssh);
            p.listen();
        }
        _ => return,
    }
    CHANGED.notify_all();
    let now = p.links.len();
    if was == 0 {
        p.bluetooth = State::Connecting;
    }
    drop(p);
    if was == 0 || now == 0 {
        unsafe { gnomac_bluetooth(now > 0) }; // the Mac's is one for all
    }
}

/// One connection, until it ends. Linux says "1" while Chrome looks for a phone, else "0", which is also its first word.
fn serve(machine: &str, id: u32) -> Result<(), String> {
    let mut cmd = vm::require()?.ssh(machine)?;
    cmd.arg(format!("exec python3 {}/passkey-sink.py mac", crate::provision::GUEST_DIR));
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    let mut from_linux = child.stdout.take().unwrap();
    let mut p = passkeys();
    let ready = p.bluetooth == State::Ready;
    match p.link(id) {
        Some(l) if ready => l.ssh = Some(child),
        _ => hang_up(&mut Some(child)), // meanwhile
    }
    drop(p);
    let mut said = [0; 64];
    while let Ok(n @ 1..) = from_linux.read(&mut said) {
        let mut p = passkeys();
        let Some(l) = p.link(id) else { break };
        let was = std::mem::replace(&mut l.linux, if said[n - 1] == b'1' { State::InUse } else { State::Ready });
        if was == State::Connecting {
            crate::app::log(&format!("passkeys: connected to '{machine}'"));
        }
        p.listen();
    }
    let mut p = passkeys();
    if let Some(l) = p.link(id) {
        l.linux = State::Connecting;
        hang_up(&mut l.ssh);
        l.ssh = None;
    }
    p.listen();
    Ok(())
}

/// For src/bluetooth.swift: 0 on, 1 macOS says no, 2 off.
#[unsafe(no_mangle)]
extern "C" fn gnomac_bluetooth_is(state: i32) {
    let mut p = passkeys();
    p.bluetooth = [State::Ready, State::Denied, State::NoBluetooth][state as usize];
    if state != 0 {
        crate::app::log("passkeys: Bluetooth is off or not allowed");
        p.links.iter_mut().for_each(|l| hang_up(&mut l.ssh));
    }
    CHANGED.notify_all();
}

/// For src/bluetooth.swift: a service's data, as the Mac hears it.
#[unsafe(no_mangle)]
extern "C" fn gnomac_bluetooth_heard(uuid: *const std::ffi::c_char, data: *const u8, len: usize) {
    if data.is_null() {
        return;
    }
    let (uuid, data) = unsafe { (CStr::from_ptr(uuid).to_string_lossy(), std::slice::from_raw_parts(data, len)) };
    if let Some(frame) = passkey_frame(&uuid, data) {
        passkeys().pass_on(&frame);
    }
}

/// For src/bluetooth.swift: Chrome looks for a phone, and the Mac hears nothing at all, not even with a new start. The phone would wait without a word.
#[unsafe(no_mangle)]
extern "C" fn gnomac_bluetooth_silent() {
    crate::app::log("passkeys: the Mac's Bluetooth hears nothing");
    for machine in passkeys().searching().map(|l| l.machine.clone()) {
        std::thread::spawn(move || {
            let say = "notify-send 'Phone passkeys' \"The Mac's Bluetooth hears nothing. Turn it off and on in the Mac's menu bar, then try again.\"";
            vm::require().and_then(|vm| vm.ask(&machine, say))
        });
    }
}

/// The machine side: an enabled unit comes back with the machine.
pub fn guest(o: &Vm, machine: &str, on: bool) -> Result<(), String> {
    let script = if on { "systemctl --user enable --now mac-passkey && chrome_anew" } else { "systemctl --user disable --now mac-passkey" };
    o.peek(machine, &chrome::guest(script), vm::SLOW).map(drop)
}

/// Is Chrome open in the machine? (It looks for Bluetooth only when it starts.)
pub fn chrome_runs(o: &Vm, machine: &str) -> bool {
    o.peek(machine, &chrome::guest("chrome_open && echo OPEN || true"), vm::SLOW).is_ok_and(|s| s.contains("OPEN"))
}

/// "Gnomac Settings" in Linux (guest/open.py): the engine brings it to this socket in the machine's folder. Any program in Linux
/// can ask, so only these words count, and nothing runs without the user seeing it.
const WORDS: [&str; 3] = ["settings", "fullscreen", "update"];
/// (machine, word)
static ASKED: Mutex<Option<(String, &'static str)>> = Mutex::new(None);

pub fn asked() -> Option<(String, &'static str)> {
    ASKED.lock().unwrap().take()
}

pub fn has_asked() -> bool {
    ASKED.lock().unwrap().is_some()
}

/// Called again and again; listens once for each machine.
pub fn answer(o: &Vm, machine: &str) {
    static LISTENING: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);
    let Ok(socket) = o.dir(machine).map(|d| d.join("open.sock")) else { return };
    let mut all = LISTENING.lock().unwrap();
    if all.contains(&socket) && socket.exists() {
        return;
    }
    let _ = std::fs::remove_file(&socket); // of a Gnomac that is gone
    all.push(socket.clone());
    let machine = machine.to_string();
    // by macOS's short name for the folder: a socket's path may have 104 bytes, and the folder's own may be longer
    // (not every disk's file system has these)
    let dir = socket.parent().unwrap();
    let short = std::fs::metadata(dir).ok().map(|d| PathBuf::from(format!("/.vol/{}/{}", d.dev(), d.ino()))).filter(|d| d.is_dir());
    match UnixListener::bind(short.as_deref().unwrap_or(dir).join("open.sock")) {
        Err(e) => crate::app::log(&format!("{}: {e}", socket.display())),
        Ok(l) => drop(std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut word = String::new();
                let _ = c.set_read_timeout(Some(Duration::from_secs(1)));
                let _ = c.take(20).read_to_string(&mut word);
                if let Some(w) = WORDS.iter().find(|w| **w == word) {
                    *ASKED.lock().unwrap() = Some((machine.clone(), w));
                }
            }
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_passkey_advertisements_leave_the_mac() {
        let ad: Vec<u8> = (1..=20).collect();
        assert_eq!(passkey_frame("FFF9", &ad).unwrap()[..3], [0xFF, 0xF9, 1]);
        assert_eq!(passkey_frame("0000fde2-0000-1000-8000-00805f9b34fb", &ad).unwrap()[21], 20);
        assert!(passkey_frame("FFF9", &ad[1..]).is_none() && passkey_frame("FFF9", &[0; 21]).is_none() && passkey_frame("FFF9", &[]).is_none());
        assert!(passkey_frame("FEAA", &ad).is_none() && passkey_frame("0000FFF9-0000-1000-8000-000000000000", &ad).is_none());
    }

    #[test]
    fn every_machine_that_searches_hears_the_phone() {
        let link = |id: u32| {
            let ssh = std::process::Command::new("cat").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            Link { machine: id.to_string(), id, ssh: Some(ssh), linux: State::Ready }
        };
        let mut p = Passkeys { bluetooth: State::Ready, links: vec![link(1), link(2)], made: 2 };
        for (frame, one, two) in [(b"a", false, false), (b"b", true, false), (b"c", true, true), (b"d", false, true), (b"e", false, false)] {
            for (l, on) in p.links.iter_mut().zip([one, two]) {
                l.linux = if on { State::InUse } else { State::Ready };
            }
            p.pass_on(frame);
            assert_eq!(p.searching().next().is_some(), one || two); // the Mac listens on while one still searches
        }
        let heard = p.links.into_iter().map(|l| String::from_utf8(l.ssh.unwrap().wait_with_output().unwrap().stdout).unwrap());
        assert_eq!(heard.collect::<Vec<_>>(), ["bc", "cd"]);
    }

    #[test]
    fn linux_can_only_ask_for_what_we_know() {
        let fake = vm::fake_vm("word", "running", "exit 1");
        // a folder too deep for a socket's path
        let vm = vm::Vm { root: fake.root.join("deep".repeat(30)), ..fake.clone() };
        std::fs::create_dir(&vm.root).unwrap();
        std::fs::rename(fake.root.join("m"), vm.root.join("m")).unwrap();
        let near = fake.root.join("near");
        std::os::unix::fs::symlink(vm.root.join("m"), &near).unwrap();
        answer(&vm, "m");
        let say = |word: &[u8]| {
            let mut c = std::os::unix::net::UnixStream::connect(near.join("open.sock")).unwrap();
            c.write_all(word).unwrap();
            drop(c);
            (0..20).find_map(|_| {
                std::thread::sleep(Duration::from_millis(20));
                asked()
            })
        };
        assert_eq!((say(b"rm -rf /"), say(b"settings"), say(&[b'x'; 99])), (None, Some(("m".into(), "settings")), None));
        std::fs::remove_file(vm.root.join("m/open.sock")).unwrap(); // the machine was made again
        answer(&vm, "m");
        assert_eq!(say(b"update"), Some(("m".into(), "update")));
        std::fs::remove_dir_all(&fake.root).unwrap();
    }

    /// Gnomac's part of scripts/e2e-passkey.sh: the real connection to a real Linux, with a made-up phone in place of the Mac's Bluetooth,
    /// which is never touched. In the folder GNOMAC_PHONE: `advert` is heard, `state` gets each state, `end` ends it.
    #[test]
    #[ignore = "scripts/e2e-passkey.sh runs it"]
    fn made_up_phone() {
        let dir = PathBuf::from(std::env::var("GNOMAC_PHONE").unwrap());
        let machine = std::env::var("GNOMAC_MACHINE").unwrap();
        passkeys().bluetooth = State::Ready;
        passkeys().add(&machine);
        let (mut log, mut last) = (std::fs::File::create(dir.join("state")).unwrap(), State::Off);
        while !dir.join("end").exists() {
            let now = state(&machine);
            if now != last {
                writeln!(log, "{now:?}").unwrap();
                last = now;
            }
            if let Ok(hex) = std::fs::read_to_string(dir.join("advert")) {
                std::fs::remove_file(dir.join("advert")).unwrap();
                let bytes: Vec<u8> = (4..hex.trim().len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
                let uuid = std::ffi::CString::new(&hex[..4]).unwrap();
                gnomac_bluetooth_heard(uuid.as_ptr(), bytes.as_ptr(), bytes.len());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
