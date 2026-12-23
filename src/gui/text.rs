//! What the window says: plain functions of the status and settings.
use super::*;
use crate::bridge::{LAN_DENIED, State};
use crate::provision::Desktop;

/// The first line of an error, short enough for a label.
fn brief(e: &str) -> String {
    let l = e.lines().next().unwrap_or_default();
    if l.chars().count() > 140 { l.chars().take(140).chain(['…']).collect() } else { l.into() }
}

/// The line under "Gnomac".
pub fn status_text(st: &Status, d: Desktop) -> String {
    let name = d.name();
    match &st.orb {
        None => return "Checking…".into(),
        Some(Detect::NotInstalled) => return "Needs OrbStack, the free Linux runtime for Macs. Install it, open it once, and come back.".into(),
        Some(Detect::TooOld(v)) => {
            return format!("OrbStack {v} is too old: {} or newer adds the GPU and Linux windows. Update it from its menu.", orb::min_version());
        }
        Some(Detect::NoCli) => return "OrbStack's command-line tool is missing: reinstall OrbStack.".into(),
        Some(Detect::Ready { .. }) => {}
    }
    if st.unknown() {
        return format!("OrbStack doesn't answer: {}", brief(st.error.as_deref().unwrap_or_default()));
    }
    if st.machine.is_none() {
        return format!("Not set up yet: one click installs {name} (about 5–10 minutes)");
    }
    if st.locked {
        return "Another Gnomac is setting up or updating this machine…".into();
    }
    if st.open() {
        return format!("{name} is open");
    }
    match &st.setup {
        _ if !st.running() => "Ready to launch".into(),
        None => "Couldn't look inside the machine; trying again".into(),
        Some(r) if r.other.is_some() => provision::other_desktop(&st.about, r.other.unwrap(), d),
        Some(r) if !r.installed => "Setup incomplete: click to finish it".into(),
        Some(r) if r.viewer_stale => format!("Fedora updated {name}'s window system: click to rebuild the viewer"),
        Some(r) if !r.complete() => "Ready to launch. Some setup steps are out of date: Repair, in Machine, runs them".into(),
        Some(_) => "Ready to launch".into(),
    }
}

/// The small line below it.
pub fn detail_text(st: &Status, d: Desktop, update: Option<&str>) -> String {
    let (name, orb) = (d.name(), if let Some(Detect::Ready { version, .. }) = &st.orb { version.as_str() } else { "" });
    let mut parts = match &st.machine {
        _ if orb.is_empty() => vec![format!("{name} on Fedora, run by OrbStack")],
        None => vec![format!("{name} on Fedora"), format!("OrbStack {orb}")],
        Some(m) => {
            let version = st.setup.as_ref().and_then(|r| r.desktop_version.as_ref()).map(|v| format!("{name} {v}"));
            version.into_iter().chain([format!("Fedora {}", m.version), format!("machine '{}'", m.name), format!("OrbStack {orb}")]).collect()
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
    match &st.orb {
        Some(Detect::Ready { .. }) if st.open() => ("Show", "macwindow"),
        Some(Detect::Ready { .. }) if !st.unknown() && (st.machine.is_none() || st.setup.as_ref().is_some_and(|r| !r.installed || r.viewer_stale)) => {
            ("Set Up", "arrow.down.circle.fill")
        }
        None | Some(Detect::Ready { .. }) => ("Launch", "play.fill"),
        Some(_) => ("Get OrbStack", "arrow.up.right.square.fill"),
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
            format!("{} · Fedora {} · {} on disk", if m.running() { "Running" } else { m.state.as_str() }, m.version, orb::human_bytes(m.disk_bytes))
        }
        None if st.orb.is_none() || st.unknown() => "Unknown: OrbStack hasn't answered".into(),
        None => format!("'{name}' does not exist yet"),
    }
}

pub fn snapshots_text(st: &Status) -> String {
    match st.snapshots.as_deref() {
        None if st.machine.is_some() || st.unknown() => "Unknown: OrbStack didn't list them".into(),
        None | Some([]) => "Instant copy-on-write snapshots. None yet.".into(),
        Some(s @ [.., last]) => format!("{} snapshot{}; latest {}", s.len(), if s.len() == 1 { "" } else { "s" }, last.created),
    }
}

pub fn setup_text(st: &Status) -> String {
    match &st.setup {
        Some(r) if r.complete() => format!("All {} setup steps current", r.total),
        Some(r) => format!("{} of {} setup steps current", r.done, r.total),
        None if st.unknown() || st.running() => "Unknown: the machine hasn't answered".into(),
        None if st.machine.is_some() => "Start the machine to check".into(),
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

pub fn lan_text(denied: bool) -> String {
    if denied {
        LAN_DENIED
    } else {
        "How the camera, microphone, clipboard and Cmd keys reach Linux. If macOS asks, allow it: this connection stays on your Mac."
    }
    .into()
}

/// The camera's, microphone's or passkeys' row: what it is, or what is wrong with it.
pub fn bridge_text(kind: Kind, on: bool, state: State) -> String {
    if kind == Kind::Passkey {
        return match state {
            _ if !on => "Sign in to websites in Linux Chrome with a passkey on your phone: scan Chrome's QR code. Uses the Mac's Bluetooth.",
            State::Off => "On: starts with the desktop.",
            State::Connecting => "On: waiting for the machine. If macOS asks whether Gnomac may use Bluetooth, allow it.",
            State::Ready => "On. The Mac listens for your phone only while Chrome shows a passkey QR code.",
            State::InUse => "Listening for your phone.",
            State::Denied => "macOS doesn't let Gnomac use Bluetooth. Allow it in System Settings → Privacy & Security → Bluetooth.",
            State::NoDevice => "The Mac's Bluetooth is off: turn it on to use a phone.",
            State::Refused => "The machine's helper refuses the connection: use Repair in Machine.",
            State::NoLan => LAN_DENIED,
        }
        .into();
    }
    let (name, pane) = if kind == Kind::Camera { ("camera", "Camera") } else { ("microphone", "Microphone") };
    match state {
        _ if !on && kind == Kind::Camera => "Appears in Linux as \"Mac Camera\" while on. macOS asks once for permission.".into(),
        _ if !on => "Appears in Linux as \"Mac Microphone\" while on. OrbStack's own microphone records silence.".into(),
        State::Off => "On: connects when the machine runs.".into(),
        State::Connecting => "On: connecting to the machine…".into(),
        State::Ready => format!("On. The Mac's {name} runs only while a Linux app uses it."),
        State::InUse => "In use by a Linux app.".into(),
        State::Denied => {
            format!("macOS doesn't let Gnomac use the {name}. Allow it in System Settings → Privacy & Security → {pane}, then turn this off and on.")
        }
        State::NoDevice => format!("No {name} found on this Mac. Connect one, then turn this off and on."),
        State::Refused => "The machine's helper refuses the connection: use Repair in Machine.".into(),
        State::NoLan => LAN_DENIED.into(),
    }
}

pub fn resources_text(r: Option<Resources>) -> String {
    let Some(r) = r else { return "Unknown".into() };
    let cpu = if r.cpu == 0 { "Automatic CPU".into() } else { format!("{} processor cores", r.cpu) };
    let mem = if r.memory_mib == 0 { "automatic memory".into() } else { format!("{} GiB memory", r.memory_mib / 1024) };
    let disk = if r.disk_bytes == 0 { "no disk limit".into() } else { format!("{} GiB disk", r.disk_bytes >> 30) };
    format!("{cpu} · {mem} · {disk}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provision::Recorded;

    fn ready() -> Status {
        Status { about: "m".into(), orb: Some(Detect::Ready { orbctl: "orbctl".into(), version: "2.3.0".into() }), ..Default::default() }
    }
    fn with(state: &str, setup: Option<Recorded>) -> Status {
        Status { machine: Some(crate::orb::Machine { state: state.into(), ..Default::default() }), setup, window: Some(false), ..ready() }
    }
    fn rec(installed: bool, done: usize) -> Option<Recorded> {
        Some(Recorded { installed, done, total: 3, ..Default::default() })
    }
    fn look(st: &Status) -> (String, &'static str) {
        (status_text(st, Desktop::Gnome), launch_button(st).0)
    }

    #[test]
    fn a_failed_query_is_never_a_no() {
        let st = Status { error: Some("orbctl: timed out".into()), ..ready() };
        assert!(look(&st).0.contains("timed out") && look(&st).1 == "Launch", "not \"Not set up yet\"");
        assert!(machine_text(&st, "m").starts_with("Unknown") && snapshots_text(&st).starts_with("Unknown") && setup_text(&st).starts_with("Unknown"));
        let st = Status { error: Some("x".into()), ..with("running", None) };
        assert!(look(&st).0.contains("trying again") && look(&st).1 == "Launch", "not \"Setup incomplete\"");
        assert!(snapshots_text(&st).starts_with("Unknown") && setup_text(&st).starts_with("Unknown"));
        assert!(detail_text(&st, Desktop::Gnome, None).contains("not everything could be checked: x"));
        // and before the first answer
        assert_eq!(look(&Status::default()), ("Checking…".into(), "Launch"));
    }

    #[test]
    fn each_state_has_its_words() {
        assert!(look(&ready()).0.starts_with("Not set up yet") && look(&ready()).1 == "Set Up");
        assert_eq!(snapshots_text(&Status { snapshots: Some(vec![]), ..with("running", None) }), "Instant copy-on-write snapshots. None yet.");
        assert_eq!(look(&with("stopped", None)), ("Ready to launch".into(), "Launch"));
        assert!(look(&with("running", rec(false, 1))).0.starts_with("Setup incomplete") && look(&with("running", rec(false, 1))).1 == "Set Up");
        assert_eq!(look(&with("running", rec(true, 3))), ("Ready to launch".into(), "Launch"));
        assert!(look(&with("running", rec(true, 2))).0.contains("out of date") && look(&with("running", rec(true, 2))).1 == "Launch");
        let stale = with("running", Some(Recorded { viewer_stale: true, ..rec(true, 3).unwrap() }));
        assert!(look(&stale).0.contains("rebuild") && look(&stale).1 == "Set Up");
        let other = with("running", Some(Recorded { other: Some(Desktop::Kde), ..rec(false, 0).unwrap() }));
        assert!(look(&other).0.contains("is set up for KDE Plasma"));
        let open = Status { window: Some(true), ..with("running", rec(true, 2)) };
        assert_eq!(look(&open), ("GNOME is open".into(), "Show"));
        let locked = Status { locked: true, ..with("running", None) };
        assert!(look(&locked).0.starts_with("Another Gnomac"));
        assert!(look(&Status { orb: Some(Detect::NotInstalled), ..Default::default() }).1 == "Get OrbStack");
        assert!(bridge_text(Kind::Camera, true, State::Denied).contains("Privacy & Security → Camera"));
        assert!(bridge_text(Kind::Passkey, true, State::NoDevice).contains("Bluetooth is off"));
        assert!(!bridge_text(Kind::Mic, false, State::Denied).contains("macOS doesn't"));
        // kept off the local network: every row names the setting, none sends to Repair
        for t in [bridge_text(Kind::Camera, true, State::NoLan), bridge_text(Kind::Passkey, true, State::NoLan), lan_text(true)] {
            assert!(t.contains("Privacy & Security → Local Network") && !t.contains("Repair"), "{t}");
        }
        assert!(!lan_text(false).contains("doesn't"));
    }
}
