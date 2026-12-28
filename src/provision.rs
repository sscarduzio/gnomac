//! Provisioning: an ordered list of idempotent, versioned steps run inside the machine.
//!
//! Every step has a shell `check_<id>` (cheap, no side effects) and `apply_<id>` (safe to rerun) in
//! guest/steps.sh. The machine remembers "<id> <version>" for each finished step in STATE_FILE.
//! A step is skipped only when its recorded version is the current one *and* its check passes, so a failed
//! run resumes where it stopped, a newer app (bumped version or changed asset) redoes just what changed, and
//! drift inside the machine (a mutter update, NetworkManager re-enabled) is repaired on the next run.
use crate::orb::Orb;
use std::collections::BTreeMap;
use std::time::Duration;

pub const GUEST_DIR: &str = "/opt/gnomac";
const STATE_FILE: &str = "~/.local/state/gnomac/steps";
const EOF_MARK: &str = "__GNOMAC_EOF__";

macro_rules! assets {
    ($($path:literal),* $(,)?) => { &[$(($path, include_str!(concat!("../guest/", $path)))),*] };
}

/// The guest's files, compiled in. Text only: guest binaries are built inside the machine from these sources. Each
/// desktop's machine gets the ones its steps use in GUEST_DIR (`assets_for`); APP_SIDE ones are piped in by the app.
pub const ASSETS: &[(&str, &str)] = assets![
    "steps.sh",
    "pref.sh",
    "prefs.sh",
    "gnome-session.sh",
    "flatpak-venus.sh",
    "mac-media.c",
    "chrome-camera.py",
    "passkey-sink.py",
    "passkey-bus.conf",
    "key-sink.py",
    "session-manager.py",
    "sinkauth.py",
    "clip-sink.py",
    "portal-name.py",
    "gnomac-settings.desktop",
    "49-gnomac.rules",
    "99-gnomac-fonts.conf",
    "10-orbsnd-quantum.conf",
    "50-gnomac-volume.conf",
    "layer/orb_uint8_layer.c",
    "layer/install.sh",
    "mdk/build.sh",
    "mdk/fetch-srpm.sh",
    "mdk/0001-mdk-default-maxFramerate-to-max.patch",
    "mdk/0002-mdk-window-title-and-fullscreen-from-env.patch",
    "mdk/0003-mdk-gnomac-menu-and-opaque-title-bar.patch",
    "mdk/0004-mdk-offer-only-mime-types-gdk-can-serve.patch",
    "mdk/0005-mdk-pass-on-finger-scrolling.patch",
    "mdk/0006-mdk-keep-the-next-frame-request.patch",
    "mdk/0007-mdk-draw-on-a-steady-beat.patch",
    "mdk/0008-mdk-let-the-host-draw-the-pointer.patch",
    "mdk/0009-mdk-pass-the-picture-on.patch",
    "gnome-ext/gnomac@gnomac/extension.js",
    "gnome-ext/gnomac@gnomac/metadata.json",
    "units/gnomac-session.service",
    "units/mac-camera.service",
    "units/mac-mic.service",
    "units/mac-passkey.service",
    "units/mac-keys.service",
    "gnomac.sudoers",
    "openai.asc",
    "rtkit-orbstack.conf",
    "dconf/00-gnomac",
    "dconf/00-gnomac.locks",
    "wallpaper/gnomac-light.svg",
    "wallpaper/gnomac-dark.svg",
    "wallpaper/gnome-default",
    "wallpaper/gnome-picker.xml",
    "wallpaper/kde-default.js",
    "wallpaper/kde-metadata.json",
    "kde/session.sh",
    "kde/prefs.sh",
    "kde/shutdown.py",
    "kde/kde-keys.c",
    "kde/window-title.c",
    "kde/scroll.c",
    "kde/hidden.c",
    "handover.h",
    "kde/through.c",
    "kde/still.c",
    "kde/build-keys.sh",
    "kde/gnomac-kde-keys.desktop",
    "kde/gnomac-session.service",
    "kde/mac-clip.service",
    "kde/kwin.conf",
    "kde/portal.conf",
    "kde/stop.conf",
    "kde/org.kde.Shutdown.service",
    "kde/kscreenlockerrc",
    "kde/kwinrc",
    "kde/powerdevilrc",
    "omarchy/omarchy.asc",
    "omarchy/session.sh",
    "omarchy/prefs.sh",
    "omarchy/window.c",
    "omarchy/keys.c",
    "omarchy/virtual-keyboard.xml",
    "omarchy/build.sh",
    "omarchy/gnomac-session.service",
    "omarchy/hyprland.conf",
    "omarchy/portal.conf",
    "omarchy/mac-clip.service",
];

/// Scripts the app pipes into the machine; never copied there.
#[cfg(test)]
const APP_SIDE: &[&str] = &["steps.sh", "pref.sh", "prefs.sh", "kde/prefs.sh", "omarchy/prefs.sh"];

/// The Linux desktops Gnomac sets up: one machine each. What differs lives in guest/ (GNOME: the files at the top
/// level; KDE Plasma: kde/; Omarchy, an experiment: omarchy/) and in the steps marked with the desktop below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desktop {
    Gnome,
    Kde,
    Omarchy,
}

pub const DESKTOPS: [Desktop; 3] = [Desktop::Gnome, Desktop::Kde, Desktop::Omarchy];
/// The desktops on Fedora. Omarchy brings its own: Arch Linux.
const FEDORA: &[Desktop] = &[Desktop::Gnome, Desktop::Kde];

impl Desktop {
    pub fn id(self) -> &'static str {
        match self {
            Desktop::Gnome => "gnome",
            Desktop::Kde => "kde",
            Desktop::Omarchy => "omarchy",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Desktop::Gnome => "GNOME",
            Desktop::Kde => "KDE Plasma",
            Desktop::Omarchy => "Omarchy",
        }
    }
    pub fn parse(s: &str) -> Option<Desktop> {
        DESKTOPS.iter().copied().find(|d| d.id() == s)
    }
    pub fn default_machine(self) -> &'static str {
        match self {
            Desktop::Gnome => "gnome",
            Desktop::Kde => "gnomac-kde",
            Desktop::Omarchy => "gnomac-omarchy",
        }
    }
    /// Its name in the app's list of desktops.
    pub fn listed(self) -> &'static str {
        if self == Desktop::Omarchy { "Omarchy (experimental)" } else { self.name() }
    }
    pub fn on_fedora(self) -> bool {
        FEDORA.contains(&self)
    }
    /// The Linux it runs on.
    pub fn system(self) -> &'static str {
        if self.on_fedora() { "Fedora" } else { "Arch Linux" }
    }
    /// Shell: "VERSION=<the desktop's>", which the app shows ("GNOME 51" / "KDE Plasma 6.8.4").
    fn look_for_version(self) -> &'static str {
        match self {
            Desktop::Gnome => "rpm -q --qf 'VERSION=%{VERSION}\\n' gnome-shell 2>/dev/null || true",
            Desktop::Kde => "rpm -q --qf 'VERSION=%{VERSION}\\n' plasma-workspace 2>/dev/null || true",
            Desktop::Omarchy => "sed -nE 's/^VERSION_ID=\"?([0-9]+(\\.[0-9]+)*).*/VERSION=\\1/p' /etc/os-release",
        }
    }
    /// How the desktop's Mac window is found (`title_matches`). GNOME: our patched viewer names it after the machine.
    /// KDE and Omarchy: our library names KWin's and Hyprland's (guest/kde/window-title.c, guest/omarchy/window.c).
    pub fn window_rule(self, machine: &str) -> String {
        match self {
            Desktop::Gnome => format!("{}{machine}", crate::app::WINDOW_TITLE),
            Desktop::Kde => format!("{KDE_TITLE}{machine}"),
            Desktop::Omarchy => format!("{OMARCHY_TITLE}{machine}"),
        }
    }
    /// The script that applies the app's preferences.
    pub fn prefs(self) -> &'static str {
        match self {
            Desktop::Gnome => "prefs.sh",
            Desktop::Kde => "kde/prefs.sh",
            Desktop::Omarchy => "omarchy/prefs.sh",
        }
    }
    /// What a tap of Option opens, if anything.
    pub fn launcher(self) -> Option<&'static str> {
        match self {
            Desktop::Gnome => Some("overview"),
            Desktop::Kde => Some("launcher"),
            Desktop::Omarchy => None,
        }
    }
    /// The step that makes the machine one that can be opened.
    fn session(self) -> &'static str {
        match self {
            Desktop::Gnome => "session",
            Desktop::Kde => "kdesession",
            Desktop::Omarchy => "omasession",
        }
    }
    /// GNOME's window is our patched viewer, built for one mutter version.
    pub fn has_viewer(self) -> bool {
        self == Desktop::Gnome
    }
    /// Immersive Mode: should the desktop's own window fill the screen when it opens? `trusted`: Gnomac may switch it to
    /// real macOS full screen. KWin's and Hyprland's own full screen leaves a see-through title strip: only without that.
    pub fn fills_screen_itself(self, trusted: bool) -> bool {
        self == Desktop::Gnome || !trusted
    }
    /// GNOME's viewer shares the Mac's clipboard itself; nested KWin and Hyprland have no path to it (src/clip.rs).
    pub fn needs_clipboard_bridge(self) -> bool {
        self != Desktop::Gnome
    }
}

const KDE_TITLE: &str = "KDE Plasma — ";
const OMARCHY_TITLE: &str = "Omarchy — ";
/// In KWin's own title, "KDE Wayland Compositor WL-0 — Press right control...", all but this is translated to Plasma's
/// language. A Plasma opened by Gnomac 0.2.1 or older has it.
pub const KWIN_OUTPUT: &str = "WL-0";

/// `rule`: Desktop::window_rule, or KWIN_OUTPUT. A window with KWin's own title could be any KDE machine's.
pub fn title_matches(rule: &str, title: &str) -> bool {
    title == rule || ((rule == KWIN_OUTPUT || rule.starts_with(KDE_TITLE)) && title.contains(KWIN_OUTPUT))
}

pub struct Step {
    pub id: &'static str,
    pub title: &'static str,
    /// Bump to make every machine redo this step on its next setup run.
    pub version: u32,
    /// Asset path prefixes this step consumes: changing one of them also reruns the step.
    pub deps: &'static [&'static str],
    /// Optional extra, only run when the user picked it.
    pub extra: bool,
    /// Only for these desktops' machines.
    pub desktops: &'static [Desktop],
}

const fn step(id: &'static str, title: &'static str, deps: &'static [&'static str]) -> Step {
    Step { id, title, version: 1, deps, extra: false, desktops: &DESKTOPS }
}
const fn fedora(id: &'static str, title: &'static str, deps: &'static [&'static str]) -> Step {
    Step { desktops: FEDORA, ..step(id, title, deps) }
}
const fn gnome(id: &'static str, title: &'static str, deps: &'static [&'static str]) -> Step {
    Step { desktops: &[Desktop::Gnome], ..step(id, title, deps) }
}
const fn kde(id: &'static str, title: &'static str, deps: &'static [&'static str]) -> Step {
    Step { desktops: &[Desktop::Kde], ..step(id, title, deps) }
}
const fn omarchy(id: &'static str, title: &'static str, deps: &'static [&'static str]) -> Step {
    Step { desktops: &[Desktop::Omarchy], ..step(id, title, deps) }
}

const fn extra(id: &'static str, title: &'static str) -> Step {
    Step { extra: true, ..fedora(id, title, &[]) }
}

pub const STEPS: &[Step] = &[
    gnome("desktop", "Installing GNOME desktop packages", &[]),
    gnome("buildtools", "Installing build tools", &[]),
    kde("kdedesktop", "Installing KDE Plasma desktop packages", &[]),
    step("assets", "Copying setup files into the machine", &[]),
    omarchy("omadesktop", "Installing Omarchy", &["omarchy/omarchy.asc"]),
    fedora("fonts", "Installing fonts for every language", &["99-gnomac-fonts.conf"]),
    step("layer", "Building the GPU text fix (Vulkan layer)", &["layer/"]),
    gnome("viewer", "Building the patched GNOME window viewer", &["mdk/"]),
    kde(
        "kdekeys",
        "Building the key helper (Cmd as Super)",
        &[
            "kde/kde-keys.c",
            "kde/window-title.c",
            "kde/scroll.c",
            "kde/hidden.c",
            "kde/through.c",
            "kde/still.c",
            "handover.h",
            "kde/build-keys.sh",
            "kde/gnomac-kde-keys.desktop",
        ],
    ),
    omarchy(
        "omawindow",
        "Building the window and key helpers (Retina, Cmd as Super)",
        &["omarchy/window.c", "handover.h", "omarchy/keys.c", "omarchy/virtual-keyboard.xml", "omarchy/build.sh"],
    ),
    step("media", "Building the camera and microphone helper", &["mac-media.c"]),
    step("trust", "Trusting the Mac user: no Linux password prompts", &["49-gnomac.rules"]),
    step("network", "Turning off NetworkManager (apps see the network as online)", &[]),
    fedora("spare", "Removing what nobody uses from Fedora's image", &[]),
    fedora("flatpak", "Setting up Flathub: GPU drivers, your Mac's languages", &["flatpak-venus.sh"]),
    Step { version: 5, ..gnome("gnome", "GNOME settings: Option key, extension, never locks or sleeps", &["gnome-ext/", "dconf/", "gnomac-settings.desktop"]) },
    kde(
        "kde",
        "Plasma settings: Option key, Mac Home, never locks or sleeps, Shut Down stops the machine",
        &["kde/kscreenlockerrc", "kde/kwinrc", "kde/powerdevilrc", "kde/org.kde.Shutdown.service", "kde/shutdown.py", "gnomac-settings.desktop"],
    ),
    omarchy("oma", "Omarchy settings: never locks", &["gnomac-settings.desktop"]),
    gnome("gnomewall", "Gnomac's wallpaper, unless you chose one", &["wallpaper/gnomac-", "wallpaper/gnome-"]),
    kde("kdewall", "Gnomac's wallpaper, unless you chose one", &["wallpaper/gnomac-", "wallpaper/kde-"]),
    step("audio", "Audio: larger buffers, volume at 100%, rtkit fix", &["10-orbsnd-quantum.conf", "50-gnomac-volume.conf", "rtkit-orbstack.conf"]),
    step("files", "Files: Mac Downloads, Documents and Home", &[]),
    // before the session: until that is there, setup goes by the apps chosen in Gnomac
    extra("chrome", "Installing Google Chrome"),
    extra("telegram", "Installing Telegram"),
    extra("whatsapp", "Installing WhatsApp"),
    extra("t3code", "Installing T3 Code"),
    extra("claude", "Installing Claude Code"),
    extra("codex", "Installing Codex"),
    extra("opencode", "Installing OpenCode"),
    extra("omp", "Installing Oh My Pi"),
    extra("agy", "Installing Antigravity CLI"),
    Step { deps: &["openai.asc"], ..extra("codexapp", "Installing ChatGPT with Codex") },
    extra("opencodeapp", "Installing the OpenCode app"),
    extra("agyapp", "Installing the Antigravity app"),
    gnome(
        "session",
        "Installing the GNOME autostart unit",
        &["units/", "gnomac.sudoers", "key-sink.py", "chrome-camera.py", "passkey-", "sinkauth.py", "session-manager.py", "gnome-session.sh"],
    ),
    kde(
        "kdesession",
        "Installing the KDE Plasma autostart unit",
        &[
            "units/mac-",
            "gnomac.sudoers",
            "key-sink.py",
            "chrome-camera.py",
            "passkey-",
            "sinkauth.py",
            "clip-sink.py",
            "kde/session.sh",
            "kde/gnomac-session.service",
            "kde/mac-clip.service",
            "kde/kwin.conf",
            "kde/portal.conf",
            "kde/stop.conf",
            "portal-name.py",
        ],
    ),
    omarchy(
        "omasession",
        "Installing the Omarchy autostart unit",
        &[
            "units/mac-",
            "gnomac.sudoers",
            "key-sink.py",
            "chrome-camera.py",
            "passkey-",
            "sinkauth.py",
            "clip-sink.py",
            "omarchy/session.sh",
            "omarchy/gnomac-session.service",
            "omarchy/hyprland.conf",
            "omarchy/portal.conf",
            "omarchy/mac-clip.service",
            "portal-name.py",
        ],
    ),
];

/// Steps an open desktop doesn't notice, as it doesn't an extra; after any other one it must be reopened to use what changed.
const QUIET: &[&str] = &["buildtools", "assets", "fonts", "trust", "network", "spare", "flatpak", "files", "media"];

/// The apps Gnomac installs on request, a needed one before what needs it: (step, name).
pub const EXTRAS: &[(&str, &str)] = &[
    ("chrome", "Google Chrome"),
    ("telegram", "Telegram"),
    ("whatsapp", "WhatsApp"),
    ("t3code", "T3 Code"),
    ("claude", "Claude Code"),
    ("codex", "Codex"),
    ("opencode", "OpenCode"),
    ("omp", "Oh My Pi"),
    ("agy", "Antigravity CLI"),
    ("codexapp", "ChatGPT with Codex"),
    ("opencodeapp", "OpenCode's desktop app"),
    ("agyapp", "Antigravity's desktop app"),
];

/// The coding agents, commands for the terminal, each with the extra that is its maker's desktop app.
pub const AGENTS: &[(&str, Option<&str>)] =
    &[("claude", None), ("codex", Some("codexapp")), ("opencode", Some("opencodeapp")), ("omp", None), ("agy", Some("agyapp"))];

/// Does extra `id` need `other`? (WhatsApp is its website in a Chrome window.)
fn needs(id: &str, other: &str) -> bool {
    id == "whatsapp" && other == "chrome"
}

/// The extras that come or go with `id`, itself included: what it needs when installing, what needs it when removing.
pub fn along_with(id: &str, install: bool) -> impl Iterator<Item = &'static str> {
    EXTRAS.iter().map(|e| e.0).filter(move |e| *e == id || if install { needs(id, e) } else { needs(e, id) })
}

const FNV: u64 = 0xcbf29ce484222325;

/// FNV-1a: stable across Rust versions and machines (std's hasher is not).
fn fnv(data: impl IntoIterator<Item = u8>, mut h: u64) -> u64 {
    for b in data {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    h
}

fn uses(s: &Step, path: &str) -> bool {
    s.deps.iter().any(|d| path.starts_with(d))
}

/// The files a machine of this desktop gets: what its steps use.
pub fn assets_for(desktop: Desktop) -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    ASSETS.iter().filter(move |(p, _)| STEPS.iter().any(|s| s.desktops.contains(&desktop) && uses(s, p)))
}

fn hash_assets<'a>(assets: impl Iterator<Item = &'a (&'static str, &'static str)>) -> u64 {
    assets.fold(FNV, |h, (path, body)| fnv(path.bytes().chain([0]).chain(body.bytes()).chain([0]), h))
}

/// steps.sh's top-level definitions, in order: (name, text) of each variable and function. A function is a one-liner
/// ending in `}` or runs to a line that is just `}`; a variable's value may span lines in double quotes.
fn definitions() -> Vec<(&'static str, String)> {
    let mut out = vec![];
    let mut lines = asset("steps.sh").lines();
    while let Some(l) = lines.next() {
        let name = l.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap_or_default();
        let rest = &l[name.len()..];
        let mut text = l.to_string();
        let mut until = |done: &dyn Fn(&str, &str) -> bool| {
            let mut last = l;
            while !done(&text, last) {
                let Some(n) = lines.next() else { break };
                text = format!("{text}\n{n}");
                last = n;
            }
        };
        match rest {
            _ if name.is_empty() => continue,
            _ if rest.starts_with("() {") => until(&|t, last| last == "}" || (!t.contains('\n') && t.trim_end().ends_with('}'))),
            _ if rest.starts_with('=') => until(&|t, _| t.matches('"').count() % 2 == 0),
            _ => continue,
        }
        out.push((name, text));
    }
    out
}

/// All of steps.sh that decides what a step does: its check_ and apply_ functions and what they use.
pub fn step_code(id: &str) -> Option<String> {
    code_of([format!("check_{id}"), format!("apply_{id}")])
}

/// These functions of steps.sh with every variable and helper they use, directly or through each other. Full-line
/// comments don't count. None: a function is missing.
fn code_of(functions: impl IntoIterator<Item = String>) -> Option<String> {
    let defs = definitions();
    let mut used = std::collections::BTreeSet::new();
    let mut todo: Vec<&str> = vec![];
    for f in functions {
        todo.push(defs.iter().find(|d| d.0 == f)?.0);
    }
    while let Some(name) = todo.pop() {
        if used.insert(name) {
            let text = &defs.iter().find(|d| d.0 == name)?.1;
            let words = text.lines().filter(|l| !l.trim_start().starts_with('#')).flat_map(|l| l.split(|c: char| !c.is_ascii_alphanumeric() && c != '_'));
            todo.extend(words.filter_map(|w| defs.iter().find(|d| d.0 == w)).map(|d| d.0));
        }
    }
    let code = defs.iter().filter(|d| used.contains(d.0)).flat_map(|d| d.1.lines()).filter(|l| !l.trim_start().starts_with('#'));
    Some(code.collect::<Vec<_>>().join("\n"))
}

/// The version recorded for a step: its own number plus the hash of its code and of the files it uses, so editing
/// either reruns it (and only on machines of a desktop that uses it).
pub fn step_version(s: &Step, desktop: Desktop) -> String {
    let h = match s.id {
        "assets" => hash_assets(assets_for(desktop)),
        id => fnv(step_code(id).unwrap_or_default().bytes(), hash_assets(ASSETS.iter().filter(|(p, _)| uses(s, p)))),
    };
    format!("{}.{h:016x}", s.version)
}

pub fn selected<'a>(desktop: Desktop, extras: &[String]) -> Vec<&'a Step> {
    STEPS.iter().filter(|s| s.desktops.contains(&desktop) && (!s.extra || extras.iter().any(|e| e == s.id || needs(e, s.id)))).collect()
}

/// Parse STATE_FILE: "<id> <version>" per line; later lines win.
pub fn parse_state(text: &str) -> BTreeMap<String, String> {
    text.lines().filter_map(|l| l.trim().split_once(' ')).map(|(k, v)| (k.to_string(), v.trim().to_string())).collect()
}

#[derive(Debug, PartialEq)]
pub enum Action {
    Skip,
    Run,
}

pub fn decide(recorded: Option<&str>, want: &str, check_ok: bool) -> Action {
    if recorded == Some(want) && check_ok { Action::Skip } else { Action::Run }
}

/// The asset's text (for scripts the app pipes into the machine directly).
pub fn asset(path: &str) -> &'static str {
    ASSETS.iter().find(|(p, _)| *p == path).unwrap_or_else(|| panic!("no guest file {path}")).1
}

/// Single-quote for the shell.
pub fn shq(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The script that runs one function from steps.sh with the app's variables set.
pub fn step_script(call: &str, mac_home: &str) -> String {
    format!(
        "GNOMAC_MAC_HOME={}\nGNOMAC_LANGUAGES={}\n{}\n{call}\n",
        shq(mac_home),
        shq(&languages(objc2_foundation::NSLocale::preferredLanguages().iter().map(|l| l.to_string()))),
        asset("steps.sh")
    )
}

/// The Mac's languages as Flatpak names them ("it-US" is "it"), English always among them.
fn languages(mac: impl Iterator<Item = String>) -> String {
    let mut all = vec!["en".to_string()];
    for l in mac.filter_map(|l| l.split(['-', '_']).next().map(str::to_lowercase)) {
        if (2..=3).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_lowercase()) && !all.contains(&l) {
            all.push(l);
        }
    }
    all.join(" ")
}

/// One script that writes the desktop's files into GUEST_DIR (in place: files built there, like the viewer, stay).
pub fn assets_script(desktop: Desktop) -> String {
    // build.sh applies every *.patch it finds: drop old ones so a renamed patch is not applied twice
    let mut s = format!("set -euo pipefail\nD={GUEST_DIR}\nsudo -n mkdir -p $D\nsudo -n rm -f $D/mdk/*.patch\n");
    for (path, body) in assets_for(desktop) {
        let mode = if path.ends_with(".sh") || path.ends_with(".py") { 755 } else { 644 };
        let dir = path.rsplit_once('/').map(|(d, _)| d).unwrap_or(".");
        s += &format!("sudo -n mkdir -p $D/{dir}\nsudo -n tee $D/{path} >/dev/null <<'{EOF_MARK}'\n{body}{EOF_MARK}\nsudo -n chmod {mode} $D/{path}\n");
    }
    s += &format!("echo {:016x} | sudo -n tee $D/.hash >/dev/null\n", hash_assets(assets_for(desktop)));
    s
}

fn assets_check(desktop: Desktop) -> String {
    format!("[ \"$(cat {GUEST_DIR}/.hash 2>/dev/null)\" = {:016x} ]", hash_assets(assets_for(desktop)))
}

fn record_script(id: &str, version: &str) -> String {
    format!("f={STATE_FILE}; mkdir -p ${{f%/*}}; {{ grep -v '^{id} ' $f 2>/dev/null || true; echo '{id} {version}'; }} > $f.new && mv $f.new $f")
}

pub enum Event<'a> {
    /// Starting step `index` of `total`
    Step {
        index: usize,
        total: usize,
        title: &'a str,
        skipped: bool,
    },
    Line(&'a str),
    /// An app of `set_extras`: starting (None), or how it went
    App(&'static str, Option<&'a Result<(), String>>),
}

/// Which desktop a machine is for, as text: the marker (written before the first step since 0.2.1; 0.2.0 wrote it on
/// KDE machines only), then the recorded steps.
const LOOK: &str = "echo \"DESKTOP=$(cat ~/.config/gnomac/desktop 2>/dev/null)\"; cat ~/.local/state/gnomac/steps 2>/dev/null || true";

/// After LOOK: "GONE=<id>" for each recorded extra that was removed inside Linux (GNOME Software, Discover, dnf).
fn look_for_extras() -> String {
    let ids = EXTRAS.iter().map(|e| e.0);
    let has = code_of(ids.clone().map(|id| format!("has_{id}"))).expect("has_ functions");
    let ids = ids.collect::<Vec<_>>().join(" ");
    format!("{has}\nfor x in {ids}; do ! grep -q \"^$x \" {STATE_FILE} 2>/dev/null || has_$x || echo \"GONE=$x\"; done")
}

/// The extras gone from the machine, and those it is to have: once it is set up its own record says so, whatever the
/// other desktop's machine has; before that, what the user `chose`.
fn extras_of(text: &str, desktop: Desktop, chose: &[String]) -> (Vec<&'static str>, Vec<String>) {
    let state = parse_state(text);
    if !state.contains_key(desktop.session()) {
        return (vec![], chose.to_vec());
    }
    let (gone, there): (Vec<_>, Vec<_>) =
        EXTRAS.iter().map(|e| e.0).filter(|e| state.contains_key(*e)).partition(|e| text.lines().any(|l| l.strip_prefix("GONE=") == Some(e)));
    (gone, there.into_iter().map(String::from).collect())
}

/// `text`: LOOK's output. A finished session says more than packages alone: 0.2.0 could start installing Plasma on a
/// GNOME machine.
fn desktop_of(text: &str) -> Option<Desktop> {
    let marker = text.lines().find_map(|l| Desktop::parse(l.strip_prefix("DESKTOP=")?.trim()));
    let state = parse_state(text);
    let first = |ids: [(&str, Desktop); 4]| ids.into_iter().find(|(id, _)| state.contains_key(*id)).map(|(_, d)| d);
    // Omarchy's machines have had the marker from the start
    marker.or_else(|| first([("session", Desktop::Gnome), ("kdesession", Desktop::Kde), ("desktop", Desktop::Gnome), ("kdedesktop", Desktop::Kde)]))
}

/// An error when the running machine was set up for another desktop than `want`.
pub fn refuse_other_desktop(orb: &Orb, machine: &str, want: Desktop) -> Result<(), String> {
    match desktop_of(&orb.peek(machine, LOOK, crate::orb::SLOW)?).filter(|d| *d != want) {
        None => Ok(()),
        Some(d) => Err(other_desktop(machine, d, want)),
    }
}

pub fn other_desktop(machine: &str, has: Desktop, want: Desktop) -> String {
    format!("machine '{machine}' is set up for {}: {} needs a machine of its own", has.name(), want.name())
}

/// What a run did.
#[derive(Default, Debug)]
pub struct Done {
    /// an open desktop must be reopened to use what changed
    pub reopen: bool,
    /// what was not done, though everything else works
    pub warnings: Vec<String>,
    /// apps chosen for a new machine that could not be installed
    pub failed: Vec<Outcome>,
}

/// Desktop files written by this Gnomac, for what runs before setup does (Update System builds the viewer).
pub fn refresh_files(orb: &Orb, machine: &str, desktop: Desktop) -> Result<(), String> {
    if orb.check(machine, &assets_check(desktop))? { Ok(()) } else { orb.ask(machine, &assets_script(desktop)).map(drop) }
}

/// Run a step and see that it worked.
fn apply_step(orb: &Orb, machine: &str, s: &Step, (check, apply): (&str, &str), on: &mut dyn FnMut(Event)) -> Result<(), String> {
    orb.script(machine, apply, &mut |l| on(Event::Line(l))).map_err(|e| format!("{}: {e}", s.title))?;
    if orb.check(machine, check)? { Ok(()) } else { Err(format!("{}: finished, but its check still fails", s.title)) }
}

/// How it went with one app.
pub type Outcome = (&'static str, Result<(), String>);

/// What the user sees an app as: its name, and for a coding agent which part of it: "OpenCode", "desktop app".
pub fn part_of(id: &str) -> (&str, Option<&'static str>) {
    let name = |id: &'static str| EXTRAS.iter().find(|e| e.0 == id).map_or(id, |e| e.1);
    match AGENTS.iter().find(|(agent, app)| *agent == id || *app == Some(id)) {
        Some((agent, _)) => (name(agent), Some(if *agent == id { "terminal command" } else { "desktop app" })),
        None => (EXTRAS.iter().find(|e| e.0 == id).map_or(id, |e| e.1), None),
    }
}

/// The same within a sentence: "OpenCode desktop app"
pub fn name_of(id: &str) -> String {
    match part_of(id) {
        (name, Some(part)) => format!("{name} {part}"),
        (name, None) => name.into(),
    }
}

/// "1 removed, 3 installed, Codex failed: no network"
pub fn summary(removed: &[Outcome], installed: &[Outcome]) -> String {
    let good = |all: &[Outcome], done: &str| match all.iter().filter(|a| a.1.is_ok()).count() {
        0 => None,
        n => Some(format!("{n} {done}")),
    };
    let failed: Vec<_> = [(removed, "removing "), (installed, "")]
        .into_iter()
        .flat_map(|(all, what)| all.iter().filter_map(move |(id, r)| Some((format!("{what}{}", name_of(id)), r.as_ref().err()?))))
        .collect();
    let bad = match failed.as_slice() {
        [] => None,
        [(name, e)] => Some(format!("{name} failed: {e}")),
        many => Some(format!("{} failed: {}", many.len(), many.iter().map(|f| f.0.as_str()).collect::<Vec<_>>().join(", "))),
    };
    let end = if bad.is_none() { "." } else { "" };
    [good(removed, "removed"), good(installed, "installed"), bad].into_iter().flatten().collect::<Vec<_>>().join(", ") + end
}

/// Select an app or not, with what must come or go with it.
pub fn choose(list: &mut Vec<String>, id: &str, install: bool) {
    for e in along_with(id, install) {
        list.retain(|x| x != e);
        if install {
            list.push(e.into());
        }
    }
}

/// Install or remove extras (and what must come or go with them) on a machine that is set up, and nothing else. One after
/// another; one that fails holds up only what needs it.
/// ponytail: no parallel downloads: most use dnf, which takes turns anyway; split download from install if this is too slow.
pub fn set_extras(
    orb: &Orb,
    machine: &str,
    desktop: Desktop,
    mac_home: &str,
    ids: &[&str],
    install: bool,
    on: &mut dyn FnMut(Event),
) -> Result<Vec<Outcome>, String> {
    refuse_other_desktop(orb, machine, desktop)?;
    if !desktop.on_fedora() {
        return Err(format!("{} has an installer of its own for apps: use that", desktop.name()));
    }
    if install {
        refresh_files(orb, machine, desktop)?; // set up by an older Gnomac, it lacks what a newer step uses
    }
    let mut all: Vec<Outcome> = vec![];
    let mut steps: Vec<_> = STEPS.iter().filter(|s| ids.iter().any(|id| along_with(id, install).any(|e| e == s.id))).collect();
    if !install {
        steps.reverse(); // WhatsApp before Chrome: without Chrome it doesn't count as there, and would be left behind
    }
    for s in steps {
        let script = |f: &str| step_script(&format!("{f}_{}", s.id), mac_home);
        if !install && !ids.contains(&s.id) && orb.check(machine, &script("has")) == Ok(false) {
            continue; // would go along, but isn't there
        }
        let check = script("check");
        let there = install && orb.check(machine, &check) == Ok(true);
        on(Event::App(s.id, None));
        let r = match all.iter().find(|(e, r)| install && r.is_err() && needs(s.id, e)) {
            Some((e, _)) => Err(format!("it needs {}, which failed", name_of(e))),
            None if !install => remove_extra(orb, machine, mac_home, s.id, on),
            None => if there { Ok(()) } else { apply_step(orb, machine, s, (&check, &script("apply")), on) }
                .and_then(|_| orb.ask(machine, &record_script(s.id, &step_version(s, desktop))).map(drop)),
        };
        let r = r.map_err(|e| e.strip_prefix(&format!("{}: ", s.title)).unwrap_or(&e).trim().to_string());
        if let Err(e) = &r {
            on(Event::Line(&format!("{}: {e}", s.title)));
        }
        on(Event::App(s.id, Some(&r)));
        if !there || r.is_err() || ids.contains(&s.id) {
            all.push((s.id, r)); // not what was there already for others
        }
    }
    Ok(all)
}

fn remove_extra(orb: &Orb, machine: &str, mac_home: &str, id: &str, on: &mut dyn FnMut(Event)) -> Result<(), String> {
    orb.script(machine, &step_script(&format!("remove_{id}"), mac_home), &mut |l| on(Event::Line(l)))?;
    orb.ask(machine, &format!("sed -i '/^{id} /d' {STATE_FILE}")).map(drop)
}

/// Run every selected step in order. Stops at the first failure (a rerun resumes there), except for two that never hold
/// up the rest. A viewer that can't be built: a warning while the one there matches the installed mutter, else an error
/// at the end (GNOME can't open). An extra: a warning, and as it isn't recorded, no later run tries it again unasked.
/// `chose`: the extras for a machine that was never set up.
pub fn run(orb: &Orb, machine: &str, desktop: Desktop, mac_home: &str, chose: &[String], on: &mut dyn FnMut(Event)) -> Result<Done, String> {
    refuse_other_desktop(orb, machine, desktop)?;
    // A machine without a finished session is new: an empty record has every preference applied (guest/pref.sh)
    let mark = format!(
        "mkdir -p ~/.config/gnomac ~/.local/state/gnomac && echo {} > ~/.config/gnomac/desktop
grep -qE '^(kde|oma)?session ' {STATE_FILE} 2>/dev/null || touch ~/.local/state/gnomac/prefs\n{LOOK}\n{}",
        desktop.id(),
        look_for_extras()
    );
    let there = orb.ask(machine, &mark)?;
    let state = parse_state(&there);
    let (gone, extras) = extras_of(&there, desktop, chose);
    for id in gone {
        // removed inside Linux: that stands, and what it left behind (a launcher) goes too
        on(Event::Line(&format!("{id} was removed in Linux")));
        remove_extra(orb, machine, mac_home, id, on)?;
    }
    let steps = selected(desktop, &extras);
    let total = steps.len();
    let mut done = Done::default();
    let mut no_viewer = None;
    for (index, s) in steps.into_iter().enumerate() {
        let want = step_version(s, desktop);
        let (check, apply) = if s.id == "assets" {
            (assets_check(desktop), assets_script(desktop))
        } else {
            (step_script(&format!("check_{}", s.id), mac_home), step_script(&format!("apply_{}", s.id), mac_home))
        };
        let recorded = state.get(s.id).map(String::as_str);
        // Skip the check when the version is stale anyway: it saves a round trip.
        let check_ok = recorded == Some(want.as_str()) && orb.check(machine, &check)?;
        if decide(recorded, &want, check_ok) == Action::Skip {
            on(Event::Step { index, total, title: s.title, skipped: true });
            continue;
        }
        on(Event::Step { index, total, title: s.title, skipped: false });
        match apply_step(orb, machine, s, (&check, &apply), on) {
            Err(e) if s.id == "viewer" => {
                on(Event::Line(&e));
                if orb.check(machine, &viewer_current())? {
                    done.warnings.push(format!("The window viewer was not rebuilt and stays as it was (Repair tries again). {e}"));
                } else {
                    no_viewer = Some(e);
                }
                continue;
            }
            Err(e) if s.extra => {
                on(Event::Line(&e));
                let name = name_of(s.id);
                done.warnings.push(if recorded.is_some() {
                    format!("{name} was not brought up to date (Repair tries again). {e}")
                } else {
                    done.failed.push((s.id, Err(e.strip_prefix(&format!("{}: ", s.title)).unwrap_or(&e).trim().to_string())));
                    format!("{name} was not installed: try again on the Apps page. {e}")
                });
                continue;
            }
            r => r?,
        }
        orb.ask(machine, &record_script(s.id, &want))?;
        done.reopen |= !s.extra && !QUIET.contains(&s.id);
    }
    if let Some(e) = no_viewer {
        return Err(format!("{e}\nEverything else is set up, but {} can't open without its window viewer: Repair tries again.", desktop.name()));
    }
    // which Gnomac last set the machine up: the app offers a setup upgrade only when this differs from itself
    orb.ask(machine, &record_script("gnomac", env!("CARGO_PKG_VERSION")))?;
    Ok(done)
}

/// Shell test: the patched viewer was built for the installed mutter (a dnf upgrade moves mutter, not the viewer).
pub fn viewer_current() -> String {
    format!(
        "[ -x {GUEST_DIR}/mdk/mutter-devkit ] && [ \"$(cat {GUEST_DIR}/mdk/mutter-devkit.version 2>/dev/null)\" = \"$(rpm -q --qf '%{{VERSION}}-%{{RELEASE}}' mutter-devkit)\" ]"
    )
}

/// What the machine recorded (no checks run: cheap enough for the status display), in one round trip.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recorded {
    pub done: usize,
    pub total: usize,
    /// the desktop's version ("51.2")
    pub desktop_version: Option<String>,
    /// mutter is newer than the viewer built for it
    pub viewer_stale: bool,
    /// a session was installed, by this or an older Gnomac: the desktop can be opened
    pub installed: bool,
    /// the extras installed on it
    pub extras: Vec<&'static str>,
    /// the machine is another desktop's
    pub other: Option<Desktop>,
    /// the Gnomac version whose setup last finished on the machine (None: before 0.1.7, or never)
    pub by: Option<String>,
}

impl Recorded {
    pub fn complete(&self) -> bool {
        self.done == self.total
    }
}

/// `chose`: the extras for a machine that was never set up.
pub fn recorded(orb: &Orb, machine: &str, desktop: Desktop, chose: &[String], limit: Duration) -> Result<Recorded, String> {
    let stale = if desktop.has_viewer() { format!("{} || echo VIEWER_STALE", viewer_current()) } else { "true".into() };
    let look = format!("{LOOK}; {}; {stale}\n{}", desktop.look_for_version(), look_for_extras());
    Ok(parse_recorded(&orb.peek(machine, &look, limit)?, desktop, chose))
}

fn parse_recorded(out: &str, desktop: Desktop, chose: &[String]) -> Recorded {
    let state = parse_state(out);
    let (_, extras) = extras_of(out, desktop, chose);
    let steps = selected(desktop, &extras);
    let done = steps.iter().filter(|s| state.get(s.id) == Some(&step_version(s, desktop))).count();
    let installed = state.contains_key(desktop.session());
    Recorded {
        done,
        total: steps.len(),
        desktop_version: out.lines().find_map(|l| l.strip_prefix("VERSION=")).map(String::from),
        viewer_stale: installed && out.lines().any(|l| l == "VIEWER_STALE"),
        installed,
        extras: EXTRAS.iter().map(|e| e.0).filter(|e| installed && extras.iter().any(|x| x == e)).collect(),
        other: desktop_of(out).filter(|d| *d != desktop),
        by: state.get("gnomac").cloned(),
    }
}

/// `bash -n` on a script: syntax only, nothing runs (tests of the scripts the app pipes into machines).
#[cfg(test)]
pub fn bash_syntax_ok(script: &str) -> bool {
    use std::io::Write;
    let mut c = std::process::Command::new("bash").arg("-n").stdin(std::process::Stdio::piped()).spawn().unwrap();
    c.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    c.wait().unwrap().success()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_as_flatpak_names_them() {
        let of = |l: &[&str]| languages(l.iter().map(|l| l.to_string()));
        assert_eq!(of(&["en-US", "it-US", "fi-US", "it"]), "en it fi");
        assert_eq!(of(&["zh-Hant-TW", "'; rm", "", "x"]), "en zh");
    }

    #[test]
    fn piped_scripts_parse() {
        for d in DESKTOPS {
            assert!(bash_syntax_ok(&assets_script(d)));
        }
        assert!(bash_syntax_ok(&viewer_current()));
        for s in STEPS.iter().filter(|s| s.id != "assets") {
            for f in ["check", "apply", "remove"].into_iter().take(if s.extra { 3 } else { 2 }) {
                assert!(bash_syntax_ok(&step_script(&format!("{f}_{}", s.id), "/Users/a b")), "{f}_{}", s.id);
            }
        }
        assert!(bash_syntax_ok(&record_script("layer", "1.ab")));
        assert!(!bash_syntax_ok("if then fi"), "the helper must catch errors");
    }

    /// Every asset makes some step rerun when it changes (else an update never reaches existing machines).
    #[test]
    fn every_asset_reruns_a_step() {
        for (path, _) in ASSETS {
            assert_ne!(APP_SIDE.contains(path), STEPS.iter().any(|s| uses(s, path)), "{path}: no step depends on it, or an app-side script is copied");
        }
    }

    #[test]
    fn decide_rules() {
        assert_eq!(decide(None, "1", false), Action::Run); // never ran
        assert_eq!(decide(None, "1", true), Action::Run); // done by hand: still recorded through apply
        assert_eq!(decide(Some("1"), "1", true), Action::Skip);
        assert_eq!(decide(Some("1"), "1", false), Action::Run); // drift: repair
        assert_eq!(decide(Some("1"), "2", true), Action::Run); // upgrade
    }

    #[test]
    fn state_parsing() {
        let s = parse_state("desktop 1\nlayer 1.00ab\n\ngarbage\ndesktop 2\n");
        assert_eq!(s.get("desktop").map(String::as_str), Some("2"));
        assert_eq!(s.get("layer").map(String::as_str), Some("1.00ab"));
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn steps_well_formed() {
        let mut ids = std::collections::HashSet::new();
        for s in STEPS {
            assert!(ids.insert(s.id), "duplicate step {}", s.id);
            if s.id != "assets" {
                // both functions extracted whole, with what they use: the text parses on its own
                let f = step_code(s.id).unwrap_or_else(|| panic!("no check_{0} or apply_{0}", s.id));
                assert!(f.contains(&format!("apply_{}() {{", s.id)) && bash_syntax_ok(&f), "{}: {f}", s.id);
            }
            for d in s.deps {
                assert!(ASSETS.iter().any(|(p, _)| p.starts_with(d)), "{} depends on missing {d}", s.id);
            }
        }
        // assets must come before anything that uses GUEST_DIR
        let pos = |id| STEPS.iter().position(|s| s.id == id).unwrap();
        assert!(pos("assets") < pos("layer") && pos("buildtools") < pos("viewer") && pos("desktop") < pos("session"));
        for (id, _) in EXTRAS {
            assert!(STEPS.iter().any(|s| s.id == *id && s.extra));
        }
        // the extension loads only on listed Shell versions: (Fedora, its GNOME) for every Fedora tested, incl. the
        // canary's (.github/workflows/canary.yml) and the image's
        let meta = asset("gnome-ext/gnomac@gnomac/metadata.json");
        for (fedora, gnome) in [("44", "50"), ("45", "51")] {
            assert!(meta.contains(&format!("\"{gnome}\"")), "extension's shell-version lacks GNOME {gnome} (Fedora {fedora})");
        }
        assert!(["44", "45"].contains(&crate::image::FEDORA), "add the image's Fedora to the list above");
    }

    #[test]
    fn extras_selection() {
        let ids = |e: &[&str]| selected(Desktop::Gnome, &e.iter().map(|s| s.to_string()).collect::<Vec<_>>()).iter().map(|s| s.id).collect::<Vec<_>>();
        assert!(!ids(&[]).contains(&"chrome"));
        assert!(ids(&["chrome"]).contains(&"chrome") && !ids(&["chrome"]).contains(&"t3code"));
        assert!(ids(&["whatsapp"]).contains(&"chrome"), "WhatsApp runs in Chrome");
        assert_eq!(ids(&EXTRAS.iter().map(|e| e.0).collect::<Vec<_>>()).len(), STEPS.iter().filter(|s| s.desktops.contains(&Desktop::Gnome)).count());
        // per desktop: each gets its own packages, settings and session; shared steps (layer, audio, ...) in both
        let kde: Vec<_> = selected(Desktop::Kde, &[]).iter().map(|s| s.id).collect();
        let gn = ids(&[]);
        for id in ["kdedesktop", "kdekeys", "kde", "kdesession", "assets", "layer", "trust", "flatpak", "audio", "files"] {
            assert!(kde.contains(&id), "kde lacks {id}");
        }
        for id in ["desktop", "buildtools", "viewer", "gnome", "session"] {
            assert!(gn.contains(&id) && !kde.contains(&id), "{id}");
        }
        assert!(!gn.contains(&"kde") && !gn.contains(&"kdesession"));
        // Omarchy is not on Fedora: nothing of that, and no extras even when chosen for another desktop
        let oma: Vec<_> = selected(Desktop::Omarchy, &["chrome".into(), "claude".into()]).iter().map(|s| s.id).collect();
        assert_eq!(oma, ["assets", "omadesktop", "layer", "omawindow", "media", "trust", "network", "oma", "audio", "files", "omasession"]);
        assert!(oma.iter().all(|id| *id == "assets" || !step_code(id).unwrap().lines().any(|l| l.contains("dnf") || l.contains("rpm "))));
        assert!(title_matches(&Desktop::Omarchy.window_rule("m"), "Omarchy — m") && !title_matches(&Desktop::Omarchy.window_rule("m"), "Omarchy — m2"));
        assert!(asset("omarchy/window.c").contains(&format!("\"{OMARCHY_TITLE}%s\"")));
        let kde = Desktop::Kde.window_rule("m");
        assert!(title_matches(&kde, "KDE Wayland Compositor WL-0 — Press right control key to grab pointer"));
        assert!(title_matches(&kde, "KDE-Wayland-Compositor WL-0 — Drücken sie die rechte Strg-Taste, um den Mauszeiger einzufangen"));
        assert!(title_matches(&kde, "KDE Plasma — m") && !title_matches(&kde, "KDE Plasma — m2") && !title_matches(&kde, "GNOME — gnome"));
        assert!(asset("kde/window-title.c").contains(&format!("u\"{KDE_TITLE}\"")));
        assert!(title_matches("GNOME — gnome", "GNOME — gnome") && !title_matches("GNOME — gnome", "GNOME — gnome2"));
    }

    #[test]
    fn agents_are_extras_after_the_apps() {
        // the Apps page: a card with the extras before the first agent, a card with a row for each agent and its app
        let first = EXTRAS.iter().position(|e| e.0 == AGENTS[0].0).unwrap();
        let mut rows: Vec<_> = AGENTS.iter().flat_map(|(id, app)| std::iter::once(*id).chain(*app)).collect();
        let mut listed: Vec<_> = EXTRAS[first..].iter().map(|e| e.0).collect();
        rows.sort();
        listed.sort();
        assert_eq!(rows, listed);
        // each can be told apart from a copy the user put there, and is fetched over https only
        for (id, app) in AGENTS {
            // the command and the desktop app never bring or take each other along
            for part in std::iter::once(*id).chain(*app) {
                assert!([true, false].iter().all(|install| along_with(part, *install).eq([part])), "{part}");
            }
            let code = step_code(id).unwrap();
            assert!(code.contains("no_other"), "{id} could replace the user's own");
            assert!(code.split("http://").count() == 1 && code.contains("https://"), "{id}");
        }
    }

    #[test]
    fn a_machine_goes_by_its_own_apps() {
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let gnome = "DESKTOP=gnome\nsession 1.a\ntelegram 1.b\n";
        // set up: what was chosen, or installed on the other desktop's machine, is not missing here
        let (r, bare) = (parse_recorded(gnome, Desktop::Gnome, &ids(&["whatsapp"])), selected(Desktop::Gnome, &[]).len());
        assert_eq!((r.extras.as_slice(), r.total), (["telegram"].as_slice(), bare + 1));
        // removed inside Linux: neither installed nor missing
        let r = parse_recorded(&format!("{gnome}GONE=telegram\n"), Desktop::Gnome, &ids(&["telegram"]));
        assert_eq!((r.extras.len(), r.total), (0, bare));
        // never set up: the choice counts
        let r = parse_recorded("DESKTOP=gnome\ndesktop 1.a\n", Desktop::Gnome, &ids(&["whatsapp"]));
        assert_eq!((r.extras.len(), r.total), (0, bare + 2));
        // "set up" comes after the apps: an interrupted first setup still knows what was chosen
        let pos = |id: &str| STEPS.iter().position(|s| s.id == id).unwrap();
        assert!(EXTRAS.iter().all(|(id, _)| pos(id) < pos("session") && pos(id) < pos("kdesession")));
        assert!(bash_syntax_ok(&look_for_extras()) && EXTRAS.iter().all(|(id, _)| look_for_extras().contains(&format!("has_{id}()"))));
    }

    #[test]
    fn apps_that_fail_or_are_gone_are_not_tried_again() {
        let log = std::env::temp_dir().join(format!("gnomac-apps-{}", std::process::id()));
        // everything works but Telegram's download; notes what is applied, removed, recorded and forgotten
        let orb = |name, state: &str| {
            let body = format!(
                r#"s=$(cat); case "$s" in *DESKTOP=*) printf '{state}';; esac
                   grep -oE "^(apply|remove)_[a-z0-9]+$|echo '[a-z0-9]+ [^']*'|sed -i '[^']*'" <<<"$s" >> {}
                   case "$s" in *$'\n'apply_telegram$'\n'*|*$'\n'check_telegram$'\n'*) echo no network; exit 1;; esac"#,
                log.display()
            );
            crate::orb::fake_orb(name, "running", &format!("{body}; true"))
        };
        // a first setup: the desktop is there all the same, and the user is told
        let o = orb("apps-new", r"DESKTOP=\n");
        let done = run(&o, "m", Desktop::Gnome, "/Users/me", &["telegram".into()], &mut |_| {}).unwrap();
        assert!(done.warnings.len() == 1 && done.warnings[0].contains("Telegram was not installed") && done.warnings[0].contains("no network"), "{done:?}");
        let seen = std::fs::read_to_string(&log).unwrap();
        assert!(seen.contains("echo 'session ") && seen.contains("echo 'gnomac ") && !seen.contains("echo 'telegram "), "{seen}");
        std::fs::remove_file(&log).unwrap();
        // set up, T3 Code removed inside Linux: forgotten, not installed again; nor is Telegram, though it was chosen
        let o2 = orb("apps-gone", r"DESKTOP=gnome\nsession 1.a\nt3code 1.a\nGONE=t3code\n");
        assert!(run(&o2, "m", Desktop::Gnome, "/Users/me", &["telegram".into()], &mut |_| {}).unwrap().warnings.is_empty());
        let seen = std::fs::read_to_string(&log).unwrap();
        assert!(seen.contains("remove_t3code\n") && seen.contains("/^t3code /d"), "{seen}");
        assert!(!seen.contains("apply_t3code\n") && !seen.contains("apply_telegram\n"), "{seen}");
        [log, o.bin, o2.bin].iter().for_each(|f| drop(std::fs::remove_file(f)));
    }

    #[test]
    fn removing_chrome_takes_whatsapp_along() {
        let log = std::env::temp_dir().join(format!("gnomac-along-{}", std::process::id()));
        // as in steps.sh: WhatsApp is only there while Chrome is
        let body = format!(
            r#"s=$(cat); L={}; touch $L; case "$s" in *"cat ~/.config/gnomac/desktop"*) printf 'DESKTOP=gnome\nsession 1.a\n';; esac
               grep -oE "^remove_[a-z0-9]+$" <<<"$s" >> $L
               ! grep -qx has_whatsapp <<<"$s" || ! grep -qx remove_chrome $L"#,
            log.display()
        );
        let o = crate::orb::fake_orb("along", "running", &body);
        let all = set_extras(&o, "m", Desktop::Gnome, "/Users/me", &["chrome"], false, &mut |_| {}).unwrap();
        assert_eq!(all.iter().map(|a| (a.0, a.1.is_ok())).collect::<Vec<_>>(), [("whatsapp", true), ("chrome", true)]);
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "remove_whatsapp\nremove_chrome\n");
        [log, o.bin].iter().for_each(|f| drop(std::fs::remove_file(f)));
    }

    #[test]
    fn several_apps_one_failing() {
        let log = std::env::temp_dir().join(format!("gnomac-several-{}", std::process::id()));
        // nothing is there until it is applied; Codex and Chrome can't be downloaded
        let body = format!(
            r#"s=$(cat); L={}; touch $L; case "$s" in *"cat ~/.config/gnomac/desktop"*) printf 'DESKTOP=gnome\nsession 1.a\n';; esac
               a=$(grep -oE "^apply_[a-z0-9]+$" <<<"$s"); c=$(grep -oE "^check_[a-z0-9]+$" <<<"$s")
               case "$a" in apply_codex|apply_chrome) echo no network; exit 1;; ?*) echo "$a" >> $L;; esac
               [ -z "$c" ] || grep -qx "apply_${{c#check_}}" $L || exit 1; true"#,
            log.display()
        );
        let o = crate::orb::fake_orb("several", "running", &body);
        let seen = std::cell::RefCell::new(vec![]);
        let mut on = |ev: Event| {
            if let Event::App(id, r) = ev {
                seen.borrow_mut().push((id, r.map(|r| r.is_ok())));
            }
        };
        let mut go = |ids: &[&str]| set_extras(&o, "m", Desktop::Gnome, "/Users/me", ids, true, &mut on).unwrap();
        // the one in the middle fails, those after it are installed
        let all = go(&["opencode", "codex", "claude"]);
        assert_eq!(all.iter().map(|a| (a.0, a.1.is_ok())).collect::<Vec<_>>(), [("claude", true), ("codex", false), ("opencode", true)]);
        assert_eq!(summary(&[], &all), "2 installed, Codex terminal command failed: no network");
        // what needs a failed one is not tried
        let all = go(&["whatsapp", "telegram"]);
        assert_eq!(summary(&[], &all), "1 installed, 2 failed: Google Chrome, WhatsApp");
        assert_eq!(all.iter().find(|a| a.0 == "whatsapp").unwrap().1, Err("it needs Google Chrome, which failed".into()));
        assert_eq!(summary(&[], &go(&["claude"])), "1 installed.");
        assert_eq!(seen.borrow()[..4], [("claude", None), ("claude", Some(true)), ("codex", None), ("codex", Some(false))]);
        assert!(!std::fs::read_to_string(&log).unwrap().contains("whatsapp"));
        let no = |id| (id, Err("no".to_string()));
        assert_eq!(summary(&[("omp", Ok(()))], &[("claude", Ok(())), no("codex")]), "1 removed, 1 installed, Codex terminal command failed: no");
        assert_eq!(summary(&[no("omp")], &[("claude", Ok(()))]), "1 installed, removing Oh My Pi terminal command failed: no");
        [log, o.bin].iter().for_each(|f| drop(std::fs::remove_file(f)));
    }

    #[test]
    fn versions_follow_code_and_files() {
        let get = |id| STEPS.iter().find(|s| s.id == id).unwrap();
        // variables and helpers count, through each other too
        assert!(step_code("desktop").unwrap().contains("adwaita-sans-fonts"), "the package list, all its lines");
        assert!(step_code("t3code").unwrap().contains("T3_SHA256="));
        assert!(step_code("fonts").unwrap().contains("warang-citi"), "a list used by a helper");
        assert!(step_code("session").unwrap().contains("ELECTRON_"), "session_env, a helper of a helper");
        assert!(!step_code("network").unwrap().contains("KDE_PKGS") && !step_code("audio").unwrap().contains("dnf"));
        assert!(step_version(get("gnome"), Desktop::Gnome).starts_with("5."));
        // a KDE-only file changes nothing for GNOME machines
        let paths = |d| assets_for(d).map(|a| a.0).collect::<Vec<_>>();
        assert!(!paths(Desktop::Gnome).iter().any(|p| p.starts_with("kde/") || p.starts_with("omarchy/") || ["clip-sink.py", "portal-name.py"].contains(p)));
        assert!(!paths(Desktop::Kde).iter().any(|p| p.starts_with("omarchy/")) && !paths(Desktop::Omarchy).iter().any(|p| p.starts_with("kde/")));
        assert!(!paths(Desktop::Kde).iter().any(|p| p.starts_with("mdk/") || p.starts_with("gnome-ext/") || *p == "units/gnomac-session.service"));
        assert!(paths(Desktop::Kde).contains(&"units/mac-keys.service") && paths(Desktop::Gnome).contains(&"units/mac-keys.service"));
        assert_ne!(step_version(get("assets"), Desktop::Gnome), step_version(get("assets"), Desktop::Kde));
        assert!(QUIET.iter().all(|q| STEPS.iter().any(|s| s.id == *q)));
        // pinned FNV-1a test vector, so a hash change is deliberate
        assert_eq!(fnv(*b"a", FNV), 0xaf63dc4c8601ec8c);
    }

    #[test]
    fn a_machine_belongs_to_one_desktop() {
        let gnome_016 = "DESKTOP=\ndesktop 1.ab\nviewer 1.cd\nsession 1.ef\n"; // no marker before 0.2.1
        assert_eq!(desktop_of(gnome_016), Some(Desktop::Gnome));
        assert_eq!(desktop_of("DESKTOP=kde\nkdedesktop 1.ab\n"), Some(Desktop::Kde));
        assert_eq!(desktop_of("DESKTOP=\nkdedesktop 1.ab\n"), Some(Desktop::Kde), "interrupted before the marker (0.2.0)");
        assert_eq!(desktop_of("DESKTOP=\ndesktop 1\nsession 1\nkdedesktop 1\n"), Some(Desktop::Gnome), "0.2.0 added Plasma to it");
        assert_eq!(desktop_of("DESKTOP=\n"), None);
        let r = parse_recorded(gnome_016, Desktop::Gnome, &[]);
        assert!(r.installed && !r.complete() && !r.viewer_stale && r.other.is_none() && r.by.is_none());
        assert_eq!(parse_recorded(gnome_016, Desktop::Kde, &[]).other, Some(Desktop::Gnome));
        assert!(!parse_recorded("DESKTOP=gnome\nVIEWER_STALE\n", Desktop::Gnome, &[]).viewer_stale, "never built is not stale");
    }

    #[test]
    fn assets_embed_safely() {
        for (path, body) in ASSETS {
            assert!(body.ends_with('\n'), "{path} must end with a newline (heredoc)");
            assert!(!body.contains(EOF_MARK), "{path} contains the heredoc marker");
            assert!(!path.contains(' ') && !path.starts_with('/') && !path.contains(".."), "bad path {path}");
        }
        let s = assets_script(Desktop::Gnome);
        assert_eq!(s.matches(&format!("<<'{EOF_MARK}'")).count(), assets_for(Desktop::Gnome).count());
        assert!(
            s.starts_with("set -euo pipefail\nD=/opt/gnomac\n")
                && s.contains("chmod 755 $D/layer/install.sh")
                && s.contains("chmod 644 $D/units/mac-mic.service")
        );
    }

    #[test]
    fn quoting() {
        assert_eq!(shq("/Users/o'brien"), r"'/Users/o'\''brien'");
        let s = step_script("check_files", "/Users/a b");
        assert!(s.starts_with("GNOMAC_MAC_HOME='/Users/a b'\n") && s.ends_with("\ncheck_files\n"));
        assert!(record_script("layer", "1.ab").contains("echo 'layer 1.ab'"));
    }

    #[test]
    fn a_viewer_that_does_not_build_holds_up_nothing_else() {
        let log = std::env::temp_dir().join(format!("gnomac-steps-{}", std::process::id()));
        // a machine where everything works but the viewer: notes each step applied and recorded
        let body = format!(
            r#"s=$(cat); case "$s" in *$'\n'apply_viewer$'\n'*|*$'\n'check_viewer$'\n'*|*"[ -x /opt/gnomac/mdk/mutter-devkit ]"*) case "$s" in *VIEWER_OK*) ;; *) echo no source; exit 1;; esac;; esac
               grep -oE "^apply_[a-z0-9]+$|echo '[a-z0-9]+ [^']*'" <<<"$s" | grep -v '()' >> {}"#,
            log.display()
        );
        let orb = crate::orb::fake_orb("steps", "running", &format!("{body}; true"));
        let err = run(&orb, "m", Desktop::Gnome, "/Users/me", &[], &mut |_| {}).unwrap_err();
        assert!(err.contains("no source") && err.contains("Everything else is set up"), "{err}");
        let seen = std::fs::read_to_string(&log).unwrap();
        let after: Vec<_> = STEPS.iter().filter(|s| !s.extra && s.desktops.contains(&Desktop::Gnome)).skip_while(|s| s.id != "viewer").skip(1).collect();
        assert!(after.len() > 3);
        for s in after {
            assert!(seen.contains(&format!("apply_{}\n", s.id)) && seen.contains(&format!("echo '{} ", s.id)), "{}: {seen}", s.id);
        }
        // neither the viewer nor the whole setup counts as done
        assert!(!seen.contains("echo 'viewer ") && !seen.contains("echo 'gnomac "), "{seen}");
        [log, orb.bin].iter().for_each(|f| drop(std::fs::remove_file(f)));
    }
}
