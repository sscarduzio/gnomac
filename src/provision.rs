//! Provisioning: an ordered list of idempotent, versioned steps run inside the machine.
//!
//! Every step has a shell `check_<id>` (cheap, no side effects) and `apply_<id>` (safe to rerun) in
//! guest/steps.sh. The machine remembers "<id> <version>" for each finished step in STATE_FILE.
//! A step is skipped only when its recorded version is the current one *and* its check passes, so a failed
//! run resumes where it stopped, a newer app (bumped version or changed asset) redoes just what changed, and
//! drift inside the machine (a mutter update, NetworkManager re-enabled) is repaired on the next run.
use crate::orb::Orb;
use std::collections::BTreeMap;

pub const GUEST_DIR: &str = "/opt/gnomac";
pub const STATE_FILE: &str = "~/.local/state/gnomac/steps";
const EOF_MARK: &str = "__GNOMAC_EOF__";

macro_rules! assets {
    ($($path:literal),* $(,)?) => { &[$(($path, include_str!(concat!("../guest/", $path)))),*] };
}

/// Every file copied to GUEST_DIR. Text only: guest binaries are built inside the machine from these sources.
pub const ASSETS: &[(&str, &str)] = assets![
    "steps.sh",
    "prefs.sh",
    "gnome-session.sh",
    "flatpak-venus.sh",
    "cam-sink.py",
    "mic-sink.py",
    "key-sink.py",
    "session-manager.py",
    "sinkauth.py",
    "clip-sink.py",
    "gnomac-settings.desktop",
    "49-gnomac.rules",
    "10-orbsnd-quantum.conf",
    "50-gnomac-volume.conf",
    "layer/orb_uint8_layer.c",
    "layer/install.sh",
    "mdk/build.sh",
    "mdk/0001-mdk-default-maxFramerate-to-max.patch",
    "mdk/0002-mdk-window-title-and-fullscreen-from-env.patch",
    "mdk/0003-mdk-toggle-fullscreen-on-sigusr1.patch",
    "mdk/0004-mdk-gnomac-menu-and-opaque-title-bar.patch",
    "mdk/0005-mdk-offer-only-mime-types-gdk-can-serve.patch",
    "gnome-ext/gnomac@gnomac/extension.js",
    "gnome-ext/gnomac@gnomac/metadata.json",
    "units/gnomac-session.service",
    "units/mac-camera.service",
    "units/mac-mic.service",
    "units/mac-keys.service",
    "gnomac.sudoers",
    "rtkit-orbstack.conf",
    "dconf/00-gnomac",
    "dconf/00-gnomac.locks",
    "kde/session.sh",
    "kde/prefs.sh",
    "kde/shutdown.py",
    "kde/kde-keys.c",
    "kde/build-keys.sh",
    "kde/gnomac-kde-keys.desktop",
    "kde/gnomac-session.service",
    "kde/mac-keys.service",
    "kde/mac-clip.service",
    "kde/kwin.conf",
    "kde/portal.conf",
    "kde/stop.conf",
    "kde/portal-name.py",
    "kde/org.kde.Shutdown.service",
    "kde/kscreenlockerrc",
    "kde/powerdevilrc",
];

/// The Linux desktops Gnomac sets up: one machine each. What differs lives in guest/ (GNOME: the files at the top
/// level; KDE Plasma: kde/) and in the steps marked with the desktop below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desktop {
    Gnome,
    Kde,
}

pub const DESKTOPS: &[Desktop] = &[Desktop::Gnome, Desktop::Kde];

impl Desktop {
    pub fn id(self) -> &'static str {
        match self {
            Desktop::Gnome => "gnome",
            Desktop::Kde => "kde",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Desktop::Gnome => "GNOME",
            Desktop::Kde => "KDE Plasma",
        }
    }
    pub fn parse(s: &str) -> Option<Desktop> {
        DESKTOPS.iter().copied().find(|d| d.id() == s)
    }
    pub fn default_machine(self) -> &'static str {
        match self {
            Desktop::Gnome => "gnome",
            Desktop::Kde => "gnomac-kde",
        }
    }
    /// The package whose version the app shows ("GNOME 51" / "KDE Plasma 6.8.4").
    pub fn version_pkg(self) -> &'static str {
        match self {
            Desktop::Gnome => "gnome-shell",
            Desktop::Kde => "plasma-workspace",
        }
    }
    /// What every window title of this desktop starts with, whatever the machine.
    pub fn title_prefix(self) -> &'static str {
        match self {
            Desktop::Gnome => "GNOME",
            Desktop::Kde => "KDE Wayland Compositor ",
        }
    }
    /// How the desktop's Mac window is found: an exact title, or a prefix when it ends in a space.
    /// GNOME: our patched viewer names it after the machine. KDE: nested KWin's fixed "KDE Wayland Compositor WL-0
    /// — ..." (ponytail: so one KDE machine's window at a time; KWin offers no title option).
    pub fn window_rule(self, machine: &str) -> String {
        match self {
            Desktop::Gnome => format!("{}{machine}", crate::app::WINDOW_TITLE),
            Desktop::Kde => self.title_prefix().into(),
        }
    }
}

pub fn title_matches(rule: &str, title: &str) -> bool {
    title == rule || (rule.ends_with(' ') && title.starts_with(rule))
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
    /// Only for this desktop's machines (None: every desktop).
    pub desktop: Option<Desktop>,
}

const fn step(id: &'static str, title: &'static str, deps: &'static [&'static str]) -> Step {
    Step { id, title, version: 1, deps, extra: false, desktop: None }
}
const fn gnome(id: &'static str, title: &'static str, deps: &'static [&'static str]) -> Step {
    Step { desktop: Some(Desktop::Gnome), ..step(id, title, deps) }
}
const fn kde(id: &'static str, title: &'static str, deps: &'static [&'static str]) -> Step {
    Step { desktop: Some(Desktop::Kde), ..step(id, title, deps) }
}

pub const STEPS: &[Step] = &[
    gnome("desktop", "Installing GNOME desktop packages", &[]),
    gnome("buildtools", "Installing build tools", &[]),
    kde("kdedesktop", "Installing KDE Plasma desktop packages", &[]),
    step("assets", "Copying setup files into the machine", &[]),
    step("layer", "Building the GPU text fix (Vulkan layer)", &["layer/"]),
    gnome("viewer", "Building the patched GNOME window viewer", &["mdk/"]),
    kde("kdekeys", "Building the key helper (Cmd as Super)", &["kde/kde-keys.c", "kde/build-keys.sh", "kde/gnomac-kde-keys.desktop"]),
    step("trust", "Trusting the Mac user: no Linux password prompts", &["49-gnomac.rules"]),
    step("network", "Turning off NetworkManager (apps see the network as online)", &[]),
    step("flatpak", "Setting up Flathub with GPU drivers", &["flatpak-venus.sh"]),
    Step {
        id: "gnome",
        title: "GNOME settings: Option key, extension, never locks or sleeps",
        version: 5,
        deps: &["gnome-ext/", "dconf/", "gnomac-settings.desktop"],
        extra: false,
        desktop: Some(Desktop::Gnome),
    },
    kde(
        "kde",
        "Plasma settings: Option key, Mac Home, never locks or sleeps, Shut Down stops the machine",
        &["kde/kscreenlockerrc", "kde/powerdevilrc", "kde/org.kde.Shutdown.service", "kde/shutdown.py", "gnomac-settings.desktop"],
    ),
    step("audio", "Audio: larger buffers, volume at 100%, rtkit fix", &["10-orbsnd-quantum.conf", "50-gnomac-volume.conf", "rtkit-orbstack.conf"]),
    step("files", "Files: Mac Downloads, Documents and Home", &[]),
    gnome(
        "session",
        "Installing the GNOME autostart unit",
        &["units/", "gnomac.sudoers", "key-sink.py", "cam-sink.py", "mic-sink.py", "sinkauth.py", "session-manager.py", "gnome-session.sh"],
    ),
    kde(
        "kdesession",
        "Installing the KDE Plasma autostart unit",
        &[
            "kde/session.sh",
            "kde/gnomac-session.service",
            "kde/mac-keys.service",
            "kde/mac-clip.service",
            "clip-sink.py",
            "kde/kwin.conf",
            "kde/portal.conf",
            "kde/stop.conf",
            "kde/portal-name.py",
            "units/mac-camera.service",
            "units/mac-mic.service",
            "gnomac.sudoers",
            "key-sink.py",
            "cam-sink.py",
            "mic-sink.py",
            "sinkauth.py",
        ],
    ),
    Step { id: "chrome", title: "Installing Google Chrome", version: 1, deps: &[], extra: true, desktop: None },
    Step { id: "t3code", title: "Installing T3 Code", version: 1, deps: &[], extra: true, desktop: None },
];

pub const EXTRAS: &[(&str, &str)] = &[("chrome", "Google Chrome"), ("t3code", "T3 Code")];

/// FNV-1a: stable across Rust versions and machines (std's hasher is not).
fn fnv(data: impl IntoIterator<Item = u8>, mut h: u64) -> u64 {
    for b in data {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    h
}

/// Hash of the assets whose paths start with one of `prefixes` (all assets when `prefixes` is None).
pub fn assets_hash(prefixes: Option<&[&str]>) -> u64 {
    let mut h = 0xcbf29ce484222325;
    for (path, body) in ASSETS {
        if prefixes.is_none_or(|ps| ps.iter().any(|p| path.starts_with(p))) {
            h = fnv(path.bytes().chain([0]).chain(body.bytes()).chain([0]), h);
        }
    }
    h
}

/// The text of `check_<id>` and `apply_<id>` in steps.sh. A function is a one-liner ending in `}` or runs to a
/// line that is just `}`. ponytail: helpers they call (`same`, `session_env`, ...) aren't included: bump the
/// step's version when changing one.
pub fn step_fns(id: &str) -> Option<String> {
    let steps = ASSETS.iter().find(|(p, _)| *p == "steps.sh")?.1;
    let mut out = String::new();
    for f in [format!("check_{id}() {{"), format!("apply_{id}() {{")] {
        let mut lines = steps.lines().skip_while(|l| !l.starts_with(&f));
        let first = lines.next()?;
        out += first;
        if !first.trim_end().ends_with('}') {
            for l in lines.by_ref() {
                out += l;
                if l == "}" {
                    break;
                }
            }
        }
    }
    Some(out)
}

/// The version recorded for a step: its own number plus the hash of its own functions and of what it consumes,
/// so editing a step reruns it.
pub fn step_version(s: &Step) -> String {
    let fns = || fnv(step_fns(s.id).unwrap_or_default().bytes(), 0xcbf29ce484222325);
    match (s.id, s.deps) {
        ("assets", _) => format!("{}.{:016x}", s.version, assets_hash(None)),
        (_, []) => format!("{}.{:016x}", s.version, fns()),
        (_, deps) => format!("{}.{:016x}", s.version, assets_hash(Some(deps)) ^ fns()),
    }
}

pub fn selected<'a>(desktop: Desktop, extras: &[String]) -> Vec<&'a Step> {
    STEPS.iter().filter(|s| s.desktop.is_none_or(|d| d == desktop) && (!s.extra || extras.iter().any(|e| e == s.id))).collect()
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
    ASSETS.iter().find(|(p, _)| *p == path).map(|(_, b)| *b).unwrap_or_default()
}

/// Single-quote for the shell.
pub fn shq(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The script that runs one function from steps.sh with the app's variables set.
pub fn step_script(call: &str, mac_home: &str) -> String {
    let steps = ASSETS.iter().find(|(p, _)| *p == "steps.sh").unwrap().1;
    format!("GNOMAC_MAC_HOME={}\n{steps}\n{call}\n", shq(mac_home))
}

/// One script that writes every asset into GUEST_DIR (in place: files built there, like the viewer, stay).
pub fn assets_script() -> String {
    // build.sh applies every *.patch it finds: drop old ones so a renamed patch is not applied twice
    let mut s = format!("set -euo pipefail\nD={GUEST_DIR}\nsudo -n mkdir -p $D\nsudo -n rm -f $D/mdk/*.patch\n");
    for (path, body) in ASSETS {
        let mode = if path.ends_with(".sh") || path.ends_with(".py") { 755 } else { 644 };
        let dir = path.rsplit_once('/').map(|(d, _)| d).unwrap_or(".");
        s += &format!("sudo -n mkdir -p $D/{dir}\nsudo -n tee $D/{path} >/dev/null <<'{EOF_MARK}'\n{body}{EOF_MARK}\nsudo -n chmod {mode} $D/{path}\n");
    }
    s += &format!("echo {:016x} | sudo -n tee $D/.hash >/dev/null\n", assets_hash(None));
    s
}

fn assets_check() -> String {
    format!("[ \"$(cat {GUEST_DIR}/.hash 2>/dev/null)\" = {:016x} ]", assets_hash(None))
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
}

/// Run every selected step in order. Stops at the first failure (a rerun resumes there).
pub fn run(orb: &Orb, machine: &str, desktop: Desktop, mac_home: &str, extras: &[String], on: &mut dyn FnMut(Event)) -> Result<(), String> {
    let steps = selected(desktop, extras);
    let state = parse_state(&orb.script(machine, &format!("cat {STATE_FILE} 2>/dev/null || true"), &mut |_| {})?);
    let total = steps.len();
    for (index, s) in steps.into_iter().enumerate() {
        let want = step_version(s);
        let (check, apply) = if s.id == "assets" {
            (assets_check(), assets_script())
        } else {
            (step_script(&format!("check_{}", s.id), mac_home), step_script(&format!("apply_{}", s.id), mac_home))
        };
        let recorded = state.get(s.id).map(String::as_str);
        // Skip the check when the version is stale anyway: it saves a round trip.
        let check_ok = recorded == Some(want.as_str()) && orb.check(machine, &check);
        if decide(recorded, &want, check_ok) == Action::Skip {
            on(Event::Step { index, total, title: s.title, skipped: true });
            continue;
        }
        on(Event::Step { index, total, title: s.title, skipped: false });
        orb.script(machine, &apply, &mut |l| on(Event::Line(l))).map_err(|e| format!("{}: {e}", s.title))?;
        if !orb.check(machine, &check) {
            return Err(format!("{}: finished, but its check still fails", s.title));
        }
        orb.script(machine, &record_script(s.id, &want), &mut |_| {})?;
    }
    // which Gnomac last set the machine up: the app offers a setup upgrade only when this differs from itself
    orb.script(machine, &record_script("gnomac", env!("CARGO_PKG_VERSION")), &mut |_| {})?;
    Ok(())
}

/// Shell test: the patched viewer was built for the installed mutter (a dnf upgrade moves mutter, not the viewer).
pub fn viewer_current() -> String {
    format!(
        "[ -x {GUEST_DIR}/mdk/mutter-devkit ] && [ \"$(cat {GUEST_DIR}/mdk/mutter-devkit.version 2>/dev/null)\" = \"$(rpm -q --qf '%{{VERSION}}-%{{RELEASE}}' mutter-devkit)\" ]"
    )
}

/// What the machine recorded (no checks run: cheap enough for the status display), in one round trip.
pub struct Recorded {
    pub done: usize,
    pub total: usize,
    pub gnome: Option<String>,
    /// mutter is newer than the viewer built for it
    pub viewer_stale: bool,
    /// the Gnomac version whose setup last finished on the machine
    pub by: Option<String>,
}

pub fn recorded_done(orb: &Orb, machine: &str, desktop: Desktop, extras: &[String]) -> Result<Recorded, String> {
    let stale = if desktop == Desktop::Gnome { format!("{} || echo VIEWER_STALE", viewer_current()) } else { "true".into() };
    let out = orb.script(
        machine,
        &format!("cat {STATE_FILE} 2>/dev/null || true; rpm -q --qf 'GNOME=%{{VERSION}}\\n' {} 2>/dev/null || true; {stale}", desktop.version_pkg()),
        &mut |_| {},
    )?;
    let gnome = out.lines().find_map(|l| l.strip_prefix("GNOME=")).map(String::from);
    let state = parse_state(&out);
    let steps = selected(desktop, extras);
    let done = steps.iter().filter(|s| state.get(s.id) == Some(&step_version(s))).count();
    Ok(Recorded { done, total: steps.len(), gnome, viewer_stale: out.lines().any(|l| l == "VIEWER_STALE"), by: state.get("gnomac").cloned() })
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
    fn piped_scripts_parse() {
        assert!(bash_syntax_ok(&assets_script()));
        assert!(bash_syntax_ok(&viewer_current()));
        for s in STEPS.iter().filter(|s| s.id != "assets") {
            for f in ["check", "apply"] {
                assert!(bash_syntax_ok(&step_script(&format!("{f}_{}", s.id), "/Users/a b")), "{f}_{}", s.id);
            }
        }
        assert!(bash_syntax_ok(&record_script("layer", "1.ab")));
        assert!(!bash_syntax_ok("if then fi"), "the helper must catch errors");
    }

    /// Every asset makes some step rerun when it changes (else an update never reaches existing machines).
    #[test]
    fn every_asset_reruns_a_step() {
        const NOT_A_STEP: &[&str] = &["steps.sh", "prefs.sh", "kde/prefs.sh"]; // steps.sh: the assets step; prefs.sh: run by the app
        for (path, _) in ASSETS {
            assert!(NOT_A_STEP.contains(path) || STEPS.iter().any(|s| s.deps.iter().any(|d| path.starts_with(d))), "{path}: no step depends on it");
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
        let steps_sh = ASSETS.iter().find(|(p, _)| *p == "steps.sh").unwrap().1;
        let mut ids = std::collections::HashSet::new();
        for s in STEPS {
            assert!(ids.insert(s.id), "duplicate step {}", s.id);
            if s.id != "assets" {
                assert!(steps_sh.contains(&format!("check_{}() {{", s.id)), "no check_{}", s.id);
                assert!(steps_sh.contains(&format!("apply_{}() {{", s.id)), "no apply_{}", s.id);
                // both functions extracted whole: each ends in `}` and the text parses on its own
                let f = step_fns(s.id).unwrap_or_else(|| panic!("can't extract {}'s functions", s.id));
                assert!(f.contains(&format!("apply_{}() {{", s.id)) && f.trim_end().ends_with('}'), "{}: {f}", s.id);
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
        let meta = ASSETS.iter().find(|(p, _)| *p == "gnome-ext/gnomac@gnomac/metadata.json").unwrap().1;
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
        assert_eq!(ids(&["t3code", "chrome"]).len(), STEPS.iter().filter(|s| s.desktop != Some(Desktop::Kde)).count());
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
        assert!(title_matches("KDE Wayland Compositor ", "KDE Wayland Compositor WL-0 — Press right control key to grab pointer"));
        assert!(title_matches("GNOME — gnome", "GNOME — gnome") && !title_matches("GNOME — gnome", "GNOME — gnome2"));
    }

    #[test]
    fn versions_follow_assets() {
        let layer = STEPS.iter().find(|s| s.id == "layer").unwrap();
        let net = STEPS.iter().find(|s| s.id == "network").unwrap();
        let own = |id| fnv(step_fns(id).unwrap().bytes(), 0xcbf29ce484222325);
        assert_eq!(step_version(net), format!("1.{:016x}", own("network"))); // no deps: its own functions only
        assert!(step_version(layer).starts_with("1."));
        assert_ne!(assets_hash(Some(&["layer/"])), assets_hash(Some(&["mdk/"])));
        assert_eq!(step_version(layer), format!("1.{:016x}", assets_hash(Some(&["layer/"])) ^ own("layer"))); // its own deps only
        // pinned FNV-1a test vector, so a hash change is deliberate
        assert_eq!(fnv(*b"a", 0xcbf29ce484222325), 0xaf63dc4c8601ec8c);
    }

    #[test]
    fn assets_embed_safely() {
        for (path, body) in ASSETS {
            assert!(body.ends_with('\n'), "{path} must end with a newline (heredoc)");
            assert!(!body.contains(EOF_MARK), "{path} contains the heredoc marker");
            assert!(!path.contains(' ') && !path.starts_with('/') && !path.contains(".."), "bad path {path}");
        }
        let s = assets_script();
        assert_eq!(s.matches(&format!("<<'{EOF_MARK}'")).count(), ASSETS.len());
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
}
