//! What the window says: plain functions of the status and settings.
use super::actions::upper;
use super::*;
use crate::bridge::State;
use crate::provision::Desktop;

/// The first line of an error, short enough for a label.
fn brief(e: &str) -> String {
    let l = e.lines().next().unwrap_or_default();
    if l.chars().count() > 140 { l.chars().take(140).chain(['…']).collect() } else { l.into() }
}

/// How a machine stands, as a colored dot in the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dot {
    Running,
    Off,
    Busy,
    Unfinished,
    Problem,
}

/// A machine's line in the list. `work`: what is being done with it, or went wrong, here; `locked`: another Gnomac works on it.
/// `today`: days since 1970, by the Mac's clock.
pub fn row_text(m: &Machine, busy: bool, work: &str, locked: bool, today: i64) -> (Dot, String) {
    let system = m.desktop.name();
    if busy {
        return (Dot::Busy, work.into());
    }
    if let Some(e) = &m.problem {
        return (Dot::Problem, upper(&brief(e)));
    }
    let dot = if m.running() { Dot::Running } else { Dot::Off };
    if work.starts_with('⚠') {
        return (if m.unfinished { Dot::Unfinished } else { dot }, work.into());
    }
    if locked {
        return (Dot::Busy, format!("{system} · {} by another Gnomac", if m.unfinished { "Being set up" } else { "Being updated" }));
    }
    let space = if m.space > 0 { format!(" · {}", vm::human_bytes(m.space)) } else { String::new() };
    match m.opened.map(day_of) {
        _ if m.unfinished => (Dot::Unfinished, format!("{system} · Setup isn't finished{space}")),
        _ if m.running() => (dot, format!("{system} · Running{space}")),
        Some(day) => (dot, format!("{system} · Off, last opened {}{space}", ago(day, today))),
        None => (dot, format!("{system} · Off, never opened{space}")),
    }
}

/// The day of a moment, by the Mac's clock: days since 1970.
pub fn day_of(t: std::time::SystemTime) -> i64 {
    let secs = t.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as libc::time_t;
    let mut d: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&secs, &mut d) };
    (secs + d.tm_gmtoff).div_euclid(86_400)
}

fn ago(day: i64, today: i64) -> String {
    match today - day {
        ..=0 => "today".into(),
        1 => "yesterday".into(),
        n @ 2..=59 => format!("{n} days ago"),
        n => format!("{} months ago", n / 30),
    }
}

/// Under its name where a new machine is asked for.
pub fn about_desktop(d: Desktop) -> &'static str {
    match d {
        Desktop::Kde => "A taskbar and a start menu, much like Windows, and settings for everything. 5 to 10 minutes, 600\u{a0}MB to download first.",
        Desktop::Gnome => "Plain and quiet: a bar at the top, an overview of all windows. 5 to 10 minutes, 600\u{a0}MB to download first.",
        Desktop::Omarchy => "Windows arrange themselves, for people who like the keyboard. 15 minutes, 4\u{a0}GB to download.",
    }
}

/// Why opening one more machine beside `names` (`n` of them) is asked about. Memory in MiB.
pub fn memory_text(names: &str, n: usize, together: u64, mac: u64) -> String {
    format!(
        "{names} {} already. Together they may use up to {} GiB of memory, and this Mac has {} GiB. When they get busy, everything can become slow.\n\nShut one down first, or give each less memory: Resources, on its System page.",
        if n == 1 { "is open" } else { "are open" },
        together >> 10,
        mac >> 10
    )
}

/// The question before a machine is deleted.
pub fn delete_text(m: &Machine, snapshots: usize) -> String {
    if !m.made {
        return "It isn't set up yet, so there is nothing in it to lose.".into();
    }
    let kept = match snapshots {
        0 => String::new(),
        1 => " and its snapshot".into(),
        n => format!(" and its {n} snapshots"),
    };
    format!(
        "Everything in this Linux is lost: its apps, its settings, the files you keep in it{kept}. This can't be undone.\n\nIt gives this Mac {} back. Your Mac's files stay, also those in the shared folder.",
        vm::human_bytes(m.space)
    )
}

/// The line under the machine's name.
pub fn status_text(st: &Status, d: Desktop, name: &str) -> String {
    match &st.vm {
        None => return "Checking…".into(),
        Some(Err(e)) => return upper(e),
        Some(Ok(_)) => {}
    }
    if st.unknown() {
        return format!("Can't read the machine: {}", brief(st.error.as_deref().unwrap_or_default()));
    }
    if st.machine.is_none() {
        let what =
            if d.on_fedora() { "about 5–10 minutes, 600\u{a0}MB to download first" } else { "about 15 minutes, 4 GB to download; its disk isn't encrypted" };
        return format!("Not set up yet: one click installs {} ({what})", d.name());
    }
    if st.locked {
        return "Another Gnomac is setting up or updating this machine…".into();
    }
    match &st.setup {
        _ if !st.running() => "Off".into(),
        None => format!("{name} is open"),
        Some(r) if r.other.is_some() => provision::other_desktop(name, r.other.unwrap(), d),
        Some(r) if !r.installed => "Setup incomplete: click to finish it".into(),
        Some(r) if !r.complete() => format!("{name} is open. Some setup steps are out of date: Repair, in System, runs them"),
        Some(_) => format!("{name} is open"),
    }
}

/// The small line below it.
pub fn detail_text(st: &Status, d: Desktop, update: Option<&str>) -> String {
    let name = d.name();
    let mut parts = match &st.machine {
        None => vec![format!("{name} on {}", d.system())],
        Some(m) => {
            let version = st.setup.as_ref().and_then(|r| r.desktop_version.as_ref()).map(|v| format!("{name} {v}"));
            version.or(Some(name.into())).into_iter().chain([m.system()]).collect()
        }
    };
    parts.extend(update.map(|v| format!("Gnomac {v} is available: Machines → General")));
    if !st.unknown() {
        parts.extend(st.error.as_deref().map(|e| format!("not everything could be checked: {}", brief(e))));
    }
    let line = parts.join(" · ");
    if st.running() { format!("{line}\n{CLOSING}") } else { line }
}
const CLOSING: &str = "Closing its window shuts Linux down. Closing the Mac's lid only pauses it.";

/// (what the big button does, its symbol)
pub const SET_UP: (&str, &str) = ("Set Up", "arrow.down.circle.fill");

pub fn launch_button(st: &Status) -> (&'static str, &'static str) {
    match &st.vm {
        Some(Ok(_)) if !st.unknown() && (st.machine.is_none() || st.setup.as_ref().is_some_and(|r| !r.installed)) => SET_UP,
        Some(Ok(_)) if st.running() => ("Show", "macwindow"),
        _ => ("Open", "play.fill"),
    }
}

#[derive(Clone, Copy)]
pub enum Stage {
    BeforeSetup,
    Stopped,
    Ready,
}

pub fn apps_hint(stage: Stage, changes: bool) -> String {
    match stage {
        Stage::BeforeSetup => "Tick what you want in Linux. It is installed at setup.".into(),
        Stage::Stopped => "Open Linux on Home to see and change its apps.".into(),
        Stage::Ready if changes => "Nothing changes until you click.".into(),
        Stage::Ready => "Tick what you want in Linux.".into(),
    }
}

/// The Apps page's one button: what a click does.
pub fn change_button(install: usize, remove: usize, stage: Stage) -> String {
    match (install, remove) {
        (0, 0) => "Install".into(),
        (1, _) if matches!(stage, Stage::BeforeSetup) => "Set Up with 1 App".into(),
        (n, _) if matches!(stage, Stage::BeforeSetup) => format!("Set Up with {n} Apps"),
        (n, 0) => format!("Install {n}"),
        (0, m) => format!("Remove {m}"),
        (n, m) => format!("Install {n}, Remove {m}"),
    }
}

pub fn import_hint(name: &str, stage: Stage, unfinished: bool) -> String {
    match stage {
        Stage::Stopped if !unfinished => format!("Bring what you use on this Mac into {name}. Linux is off: an import starts it."),
        Stage::Ready if !unfinished => format!("Bring what you use on this Mac into {name}. Nothing on the Mac changes."),
        _ => "Set up Linux first: click the big button on Home. Then bring over what you use on this Mac.".into(),
    }
}

pub fn app_text(id: &str) -> &'static str {
    match id {
        "chrome" => "Google's own browser, with the Mac's camera.",
        "telegram" => "Telegram Desktop. Sign in with your phone.",
        "whatsapp" => "WhatsApp Web in its own window. Needs Google Chrome.",
        "t3code" => "One window for Claude Code, Codex and OpenCode.",
        "claude" => "By Anthropic.",
        "codex" => "By OpenAI. The desktop app is ChatGPT, 1.7 GB.",
        "opencode" => "Works with many models, some free.",
        "omp" => "The omp command.",
        "agy" => "By Google. The agy command.",
        _ => "",
    }
}

pub fn machine_text(st: &Status) -> String {
    match &st.machine {
        Some(m) => {
            format!("{} · {} · {} on disk", if m.running() { "Running" } else { "Shut down" }, m.system(), vm::human_bytes(m.space))
        }
        None if st.vm.is_none() || st.unknown() => "Unknown".into(),
        None => "Not set up yet".into(),
    }
}

pub fn snapshots_text(st: &Status) -> String {
    match st.snapshots.as_deref() {
        None if st.machine.is_some() || st.unknown() => "Unknown: could not be listed".into(),
        None | Some([]) => "Copies to go back to. None yet.".into(),
        Some(s @ [.., last]) => format!("{} snapshot{}; latest {}", s.len(), if s.len() == 1 { "" } else { "s" }, last.created),
    }
}

pub fn setup_text(st: &Status) -> String {
    match &st.setup {
        Some(r) if r.complete() => format!("All {} setup steps current", r.total),
        Some(r) => format!("{} of {} setup steps current", r.done, r.total),
        None if st.unknown() || st.running() => "Unknown: the machine hasn't answered".into(),
        None if st.machine.is_some() => "Open Linux to check".into(),
        None => "Not set up".into(),
    }
}

pub fn keyboard_text(mac_layout: Option<&str>, follow: bool) -> String {
    match mac_layout {
        _ if !follow => "Off: Linux keeps its own layout".into(),
        Some(n) => format!("Linux types like this Mac: {n}. The right Option key types the symbols, the left one is Alt"),
        None => "Follows the Mac's keyboard layout".into(),
    }
}

pub fn version_text(update: Option<&str>, checking: bool) -> String {
    let own = env!("CARGO_PKG_VERSION");
    match update {
        Some(v) => format!("Gnomac {v} is available (you have {own})."),
        None if checking => format!("Gnomac {own}. No newer version known."),
        None => format!("Gnomac {own}. Checking is off."),
    }
}

/// The camera's and the microphone's rows. The switch is ours, the engine's to keep; macOS has its own on top.
pub const MEDIA: [&str; 2] = [
    "While on, Linux programs find \"Mac Camera\", and it films only while one of them uses it. macOS asks once for permission.",
    "While on, Linux programs can record, and the Mac listens only while one of them does. Off, they hear silence. macOS asks once for permission.",
];

pub const OPTION: &str =
    "The left Option key is Linux's Super key, and Cmd is Alt. Works in a window too, and needs no permission: macOS keeps few shortcuts with Option.";

/// The shortcuts' row. `allowed`: Gnomac is on under Accessibility.
pub fn shortcuts_text(on: bool, allowed: bool) -> &'static str {
    match (on, allowed) {
        (false, _) => "Off: Cmd-Space, Cmd-Tab and others stay the Mac's.",
        (_, true) => "On: Cmd-Space, Cmd-Tab, screenshots and the like. Control-Option-Esc gives them back to the Mac until you leave the window.",
        _ => "Not yet allowed: turn Gnomac on in System Settings → Privacy & Security → Accessibility. Already on there? Remove it with −, then add it again.",
    }
}

/// The passkeys' row: what it is, or what is wrong with it.
pub fn passkey_text(on: bool, state: State) -> &'static str {
    match state {
        _ if !on => "Sign in to websites in Linux Chrome with a passkey on your phone: scan Chrome's QR code. Uses the Mac's Bluetooth.",
        State::Off => "On: starts with the desktop.",
        State::Connecting => "On: waiting for Linux. If macOS asks whether Gnomac may use Bluetooth, allow it.",
        State::Ready => "On. The Mac listens for your phone only while Chrome shows a passkey QR code.",
        State::InUse => "Listening for your phone.",
        State::Denied => "macOS doesn't let Gnomac use Bluetooth. Allow it in System Settings → Privacy & Security → Bluetooth.",
        State::NoBluetooth => "The Mac's Bluetooth is off: turn it on to use a phone.",
    }
}

/// `mac`: its cores and memory (MiB).
pub fn resources_text(st: &Status, mac: (u64, u64)) -> String {
    let Some(r) = st.resources.map(|r| r.on(mac)) else { return if st.unknown() { "Unknown" } else { "Can be changed once Linux is set up." }.into() };
    let used = st.machine.as_ref().map(|m| format!(" ({} used)", vm::human_bytes(m.disk_bytes))).unwrap_or_default();
    let disk = if r.disk_bytes == 0 { "disk unknown".into() } else { format!("{} GiB disk{used}", r.disk_bytes >> 30) };
    format!(
        "{} of {} processor cores · up to {} of {} GiB memory · {disk}.\nThese are limits: Linux takes memory as it needs it and gives unused memory back.",
        r.cpu,
        mac.0,
        r.memory_mib >> 10,
        mac.1 >> 10
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provision::Recorded;

    fn ready() -> Status {
        Status { vm: Some(Ok(crate::vm::Vm { bin: "".into(), engine: "".into(), root: "".into() })), ..Default::default() }
    }
    fn with(state: &str, setup: Option<Recorded>) -> Status {
        Status { machine: Some(crate::vm::Machine { state: state.into(), ..Default::default() }), setup, ..ready() }
    }
    fn rec(installed: bool, done: usize) -> Option<Recorded> {
        Some(Recorded { installed, done, total: 3, ..Default::default() })
    }
    fn look(st: &Status) -> (String, &'static str) {
        (status_text(st, Desktop::Gnome, "GNOME"), launch_button(st).0)
    }

    #[test]
    fn the_list_says_how_each_stands() {
        let day = |n: u64| Some(std::time::UNIX_EPOCH + Duration::from_secs(n * 86_400 + 43_200));
        let m = Machine { desktop: Desktop::Kde, made: true, state: "stopped".into(), space: 5 << 30, opened: day(100), ..Default::default() };
        let today = day_of(day(100).unwrap());
        let says = |m: &Machine| row_text(m, false, "Updated.", false, today + 1);
        assert_eq!(says(&m), (Dot::Off, "KDE Plasma · Off, last opened yesterday · 5.0 GiB".into()));
        assert_eq!(says(&Machine { opened: None, space: 0, ..m.clone() }).1, "KDE Plasma · Off, never opened");
        assert_eq!(says(&Machine { state: "running".into(), ..m.clone() }), (Dot::Running, "KDE Plasma · Running · 5.0 GiB".into()));
        assert_eq!(says(&Machine { unfinished: true, ..m.clone() }).0, Dot::Unfinished);
        assert_eq!(says(&Machine { problem: Some("x can't be read".into()), ..m.clone() }), (Dot::Problem, "X can't be read".into()));
        assert_eq!(row_text(&m, true, "Setting up, step 2 of 9", true, today), (Dot::Busy, "Setting up, step 2 of 9".into()));
        assert_eq!(row_text(&m, false, "⚠️ No network", false, today), (Dot::Off, "⚠️ No network".into()));
        assert!(row_text(&m, false, "", true, today).1.contains("another Gnomac"));
        assert_eq!(
            [0, -1, 1, 2, 59, 60, 400].map(|n| ago(100, 100 + n)),
            ["today", "today", "yesterday", "2 days ago", "59 days ago", "2 months ago", "13 months ago"]
        );
        assert!(delete_text(&m, 2).contains("its 2 snapshots") && delete_text(&m, 0).contains("5.0 GiB back") && !delete_text(&m, 0).contains("snapshot"));
        assert!(delete_text(&Machine { made: false, ..m }, 0).contains("nothing in it"));
    }

    #[test]
    fn a_failed_query_is_never_a_no() {
        let st = Status { error: Some("timed out".into()), ..ready() };
        assert!(look(&st).0.contains("timed out") && look(&st).1 == "Open", "not \"Not set up yet\"");
        assert!(machine_text(&st).starts_with("Unknown") && snapshots_text(&st).starts_with("Unknown") && setup_text(&st).starts_with("Unknown"));
        let st = Status { error: Some("x".into()), ..with("running", None) };
        assert_eq!(look(&st), ("GNOME is open".into(), "Show"), "not \"Setup incomplete\"");
        assert!(snapshots_text(&st).starts_with("Unknown") && setup_text(&st).starts_with("Unknown"));
        assert!(detail_text(&st, Desktop::Gnome, None).contains("not everything could be checked: x"));
        // and before the first answer
        assert_eq!(look(&Status::default()), ("Checking…".into(), "Open"));
    }

    #[test]
    fn each_state_has_its_words() {
        assert!(look(&ready()).0.starts_with("Not set up yet") && look(&ready()).1 == "Set Up");
        assert_eq!(snapshots_text(&Status { snapshots: Some(vec![]), ..with("running", None) }), "Copies to go back to. None yet.");
        assert_eq!(look(&with("stopped", None)), ("Off".into(), "Open"));
        assert!(look(&with("running", rec(false, 1))).0.starts_with("Setup incomplete") && look(&with("running", rec(false, 1))).1 == "Set Up");
        assert_eq!(look(&with("running", rec(true, 3))), ("GNOME is open".into(), "Show"));
        assert!(detail_text(&with("running", rec(true, 3)), Desktop::Gnome, None).ends_with(CLOSING));
        assert!(!detail_text(&with("stopped", None), Desktop::Gnome, None).contains(CLOSING));
        assert!(look(&with("running", rec(true, 2))).0.contains("out of date") && look(&with("running", rec(true, 2))).1 == "Show");
        let other = with("running", Some(Recorded { other: Some(Desktop::Kde), ..rec(false, 0).unwrap() }));
        assert!(look(&other).0.contains("is set up for KDE Plasma"));
        let locked = Status { locked: true, ..with("running", None) };
        assert!(look(&locked).0.starts_with("Another Gnomac"));
        assert_eq!(look(&Status { vm: Some(Err("no engine".into())), ..Default::default() }), ("No engine".into(), "Open"));
        let st = |cpu, memory_mib| Status { resources: Some(Resources { cpu, memory_mib, disk_bytes: 100 << 30 }), ..with("stopped", None) };
        let says = |cpu, mem, mac| resources_text(&st(cpu, mem), mac);
        assert!(says(0, 0, (10, 64 << 10)).starts_with("9 of 10 processor cores · up to 16 of 64 GiB memory · 100 GiB disk ("), "automatic, in figures");
        assert!(says(0, 0, (8, 16 << 10)).starts_with("7 of 8 processor cores · up to 8 of 16 GiB memory"), "half of a small Mac's");
        assert!(says(4, 6 << 10, (10, 64 << 10)).starts_with("4 of 10 processor cores · up to 6 of 64 GiB memory"), "as chosen");
        assert!(passkey_text(true, State::NoBluetooth).contains("Bluetooth is off") && !passkey_text(false, State::Denied).contains("doesn't"));
    }
}
