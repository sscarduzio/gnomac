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

/// The line under "Gnomac".
pub fn status_text(st: &Status, d: Desktop) -> String {
    let name = d.name();
    match &st.vm {
        None => return "Checking…".into(),
        Some(Err(e)) => return upper(e),
        Some(Ok(_)) => {}
    }
    if st.unknown() {
        return format!("Can't read the machine: {}", brief(st.error.as_deref().unwrap_or_default()));
    }
    if st.machine.is_none() {
        let what = if d.on_fedora() {
            "about 5–10 minutes, 600 MB to download first"
        } else {
            "about 15 minutes, 4 GB to download; an experiment, its disk isn't encrypted"
        };
        return format!("Not set up yet: one click installs {name} ({what})");
    }
    if st.locked {
        return "Another Gnomac is setting up or updating this machine…".into();
    }
    match &st.setup {
        _ if !st.running() => "Ready to launch".into(),
        None => format!("{name} is open"),
        Some(r) if r.other.is_some() => provision::other_desktop(&st.about, r.other.unwrap(), d),
        Some(r) if !r.installed => "Setup incomplete: click to finish it".into(),
        Some(r) if !r.complete() => format!("{name} is open. Some setup steps are out of date: Repair, in Machine, runs them"),
        Some(_) => format!("{name} is open"),
    }
}

/// The small line below it.
pub fn detail_text(st: &Status, d: Desktop, update: Option<&str>) -> String {
    let name = d.name();
    let mut parts = match &st.machine {
        None => {
            vec![format!("{name} on {}", d.system()), "Machines from Gnomac 0.3 and older stay in OrbStack, untouched: this version sets up a new one".into()]
        }
        Some(m) => {
            let version = st.setup.as_ref().and_then(|r| r.desktop_version.as_ref()).map(|v| format!("{name} {v}"));
            version.into_iter().chain([m.system(), format!("machine '{}'", m.name)]).collect()
        }
    };
    parts.extend(update.map(|v| format!("Gnomac {v} is available: Settings → Startup")));
    if !st.unknown() {
        parts.extend(st.error.as_deref().map(|e| format!("not everything could be checked: {}", brief(e))));
    }
    parts.join(" · ")
}

/// (what the big button does, its symbol)
pub fn launch_button(st: &Status) -> (&'static str, &'static str) {
    match &st.vm {
        Some(Ok(_)) if !st.unknown() && (st.machine.is_none() || st.setup.as_ref().is_some_and(|r| !r.installed)) => ("Set Up", "arrow.down.circle.fill"),
        Some(Ok(_)) if st.running() => ("Show", "macwindow"),
        _ => ("Launch", "play.fill"),
    }
}

#[derive(Clone, Copy)]
pub enum Stage {
    BeforeSetup,
    Stopped,
    Ready,
}

pub fn apps_hint(d: Desktop, stage: Stage, changes: bool) -> String {
    match stage {
        Stage::BeforeSetup => "Tick what you want in Linux. It is installed at setup.".into(),
        Stage::Stopped => format!("Launch {} on Home to see and change its apps.", d.name()),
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

pub fn import_hint(d: Desktop, stage: Stage) -> String {
    match stage {
        Stage::BeforeSetup => "Set up Linux first: click the big button on Home. Then bring over what you use on this Mac.".into(),
        Stage::Stopped => format!("Launch {} on Home, then bring over what you use on this Mac.", d.name()),
        Stage::Ready => format!("Bring what you use on this Mac into your {} machine. Nothing on the Mac changes.", d.name()),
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

pub fn machine_text(st: &Status, name: &str) -> String {
    match &st.machine {
        Some(m) => {
            format!("{} · {} · {} on disk", if m.running() { "Running" } else { "Shut down" }, m.system(), vm::human_bytes(m.disk_bytes))
        }
        None if st.vm.is_none() || st.unknown() => "Unknown".into(),
        None => format!("'{name}' does not exist yet"),
    }
}

pub fn snapshots_text(st: &Status) -> String {
    match st.snapshots.as_deref() {
        None if st.machine.is_some() || st.unknown() => "Unknown: could not be listed".into(),
        None | Some([]) => "Copies of Linux to go back to, made in a moment. None yet.".into(),
        Some(s @ [.., last]) => format!("{} snapshot{}; latest {}", s.len(), if s.len() == 1 { "" } else { "s" }, last.created),
    }
}

pub fn setup_text(st: &Status) -> String {
    match &st.setup {
        Some(r) if r.complete() => format!("All {} setup steps current", r.total),
        Some(r) => format!("{} of {} setup steps current", r.done, r.total),
        None if st.unknown() || st.running() => "Unknown: the machine hasn't answered".into(),
        None if st.machine.is_some() => "Launch it to check".into(),
        None => "Not set up".into(),
    }
}

pub fn keyboard_text(mac_layout: Option<&str>, follow: bool) -> String {
    match mac_layout {
        _ if !follow => "Off: Linux keeps its own layout".into(),
        Some(n) => match app::xkb_for_mac_layout(n) {
            Some((_, name)) => format!("Linux types like this Mac: {name} (Mac variant)"),
            None => format!("The Mac's layout ({n}) has no Linux match yet; Linux keeps its own"),
        },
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
    let Some(r) = st.resources.map(|r| r.on(mac)) else { return "Unknown".into() };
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
        Status { about: "m".into(), vm: Some(Ok(crate::vm::Vm { bin: "".into(), engine: "".into(), root: "".into() })), ..Default::default() }
    }
    fn with(state: &str, setup: Option<Recorded>) -> Status {
        Status { machine: Some(crate::vm::Machine { state: state.into(), ..Default::default() }), setup, ..ready() }
    }
    fn rec(installed: bool, done: usize) -> Option<Recorded> {
        Some(Recorded { installed, done, total: 3, ..Default::default() })
    }
    fn look(st: &Status) -> (String, &'static str) {
        (status_text(st, Desktop::Gnome), launch_button(st).0)
    }

    #[test]
    fn a_failed_query_is_never_a_no() {
        let st = Status { error: Some("timed out".into()), ..ready() };
        assert!(look(&st).0.contains("timed out") && look(&st).1 == "Launch", "not \"Not set up yet\"");
        assert!(machine_text(&st, "m").starts_with("Unknown") && snapshots_text(&st).starts_with("Unknown") && setup_text(&st).starts_with("Unknown"));
        let st = Status { error: Some("x".into()), ..with("running", None) };
        assert_eq!(look(&st), ("GNOME is open".into(), "Show"), "not \"Setup incomplete\"");
        assert!(snapshots_text(&st).starts_with("Unknown") && setup_text(&st).starts_with("Unknown"));
        assert!(detail_text(&st, Desktop::Gnome, None).contains("not everything could be checked: x"));
        // and before the first answer
        assert_eq!(look(&Status::default()), ("Checking…".into(), "Launch"));
    }

    #[test]
    fn each_state_has_its_words() {
        assert!(look(&ready()).0.starts_with("Not set up yet") && look(&ready()).1 == "Set Up");
        assert!(
            detail_text(&ready(), Desktop::Gnome, None).contains("stay in OrbStack")
                && !detail_text(&with("stopped", None), Desktop::Gnome, None).contains("OrbStack")
        );
        assert_eq!(snapshots_text(&Status { snapshots: Some(vec![]), ..with("running", None) }), "Copies of Linux to go back to, made in a moment. None yet.");
        assert_eq!(look(&with("stopped", None)), ("Ready to launch".into(), "Launch"));
        assert!(look(&with("running", rec(false, 1))).0.starts_with("Setup incomplete") && look(&with("running", rec(false, 1))).1 == "Set Up");
        assert_eq!(look(&with("running", rec(true, 3))), ("GNOME is open".into(), "Show"));
        assert!(look(&with("running", rec(true, 2))).0.contains("out of date") && look(&with("running", rec(true, 2))).1 == "Show");
        let other = with("running", Some(Recorded { other: Some(Desktop::Kde), ..rec(false, 0).unwrap() }));
        assert!(look(&other).0.contains("is set up for KDE Plasma"));
        let locked = Status { locked: true, ..with("running", None) };
        assert!(look(&locked).0.starts_with("Another Gnomac"));
        assert_eq!(look(&Status { vm: Some(Err("no engine".into())), ..Default::default() }), ("No engine".into(), "Launch"));
        let st = |cpu, memory_mib| Status { resources: Some(Resources { cpu, memory_mib, disk_bytes: 100 << 30 }), ..with("stopped", None) };
        let says = |cpu, mem, mac| resources_text(&st(cpu, mem), mac);
        assert!(says(0, 0, (10, 64 << 10)).starts_with("9 of 10 processor cores · up to 16 of 64 GiB memory · 100 GiB disk ("), "automatic, in figures");
        assert!(says(0, 0, (8, 16 << 10)).starts_with("7 of 8 processor cores · up to 8 of 16 GiB memory"), "half of a small Mac's");
        assert!(says(4, 6 << 10, (10, 64 << 10)).starts_with("4 of 10 processor cores · up to 6 of 64 GiB memory"), "as chosen");
        assert!(passkey_text(true, State::NoBluetooth).contains("Bluetooth is off") && !passkey_text(false, State::Denied).contains("doesn't"));
    }
}
