mod app;
mod ax;
mod bridge;
mod chrome;
mod clip;
mod dotfiles;
mod gui;
mod image;
mod keys;
mod orb;
mod provision;
mod t3;

use app::Config;

const USAGE: &str = "gnomac: a GNOME (or KDE Plasma, or as an experiment Omarchy) desktop on your Mac, run by OrbStack.

With no arguments it opens the app (window + menu-bar item). Commands, for scripts and tests:
  version                   Gnomac's version
  status                    OrbStack, machine, setup and window state
  setup [--desktop gnome|kde|omarchy] [--extras a,b]
                            create the machine if needed and provision it (extras: chrome, telegram, whatsapp, t3code; coding agents:
                            claude, codex, opencode, omp, agy; their desktop apps: codexapp, opencodeapp, agyapp).
                            --desktop switches to that desktop and its own machine (gnome / gnomac-kde / gnomac-omarchy; Omarchy installs apps itself)
  open | close              open / close the desktop's window
  update                    snapshot, then update Fedora packages and Flatpak apps (same Fedora release), or Omarchy its way
  fullscreen                switch the desktop's window in or out of macOS full screen (Control-Option-Command-F)
  install APP... | remove APP...  those apps, in Linux
  start | stop              start / stop the machine
  chrome-import [PROFILE]   copy a Mac Chrome profile's logins, bookmarks and history into Linux Chrome
  t3-import                 copy the T3 web app's preferences (labs, threads, ...) into T3 Code in Linux
  ssh-import | gh-import    link the Mac's ~/.ssh into Linux | GitHub CLI settings and login
                            (no PROFILE: lists them; macOS asks before Gnomac reads Chrome's Keychain key)
  snapshot [NAME] | snapshots | restore NAME
  export                    full backup to ~/gnomac backups/
  delete                    delete the machine and all its files
  set passkey on|off        sign in to websites in Linux Chrome with a passkey on your phone
  set camera|mic on|off      Mac camera/microphone into Linux; remembered, resumed when the desktop opens
  set immersive|keyboard|cmd-capture|dark|large-text|clipboard|autostart|launch-on-open|update-check on|off
GNOMAC_DESKTOP and GNOMAC_MACHINE choose another desktop or machine for one command; neither is saved.";

/// Print a note, if there is one.
fn say(note: String) {
    if !note.is_empty() {
        println!("{note}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Finder/LaunchServices may pass -psn_...; anything else that is not a command is an error.
    if args.iter().all(|a| a.starts_with("-psn")) {
        return gui::run();
    }
    if let Err(e) = cli(&args) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

/// Install or remove apps, saying how each went; an error if one failed.
fn change_apps(o: &orb::Orb, ids: &[&str], install: bool) -> Result<(), String> {
    let done = if install { "installed" } else { "removed" };
    let (remove, add): (&[&str], &[&str]) = if install { (&[], ids) } else { (ids, &[]) };
    let (gone, new) = app::set_extras(o, remove, add, &mut |ev| match ev {
        provision::Event::Line(l) => app::log(l),
        provision::Event::App(id, Some(r)) => println!("{}: {}", provision::name_of(id), if r.is_ok() { done } else { "failed" }),
        _ => {}
    })?;
    let text = provision::summary(&gone, &new);
    if gone.iter().chain(&new).any(|a| a.1.is_err()) {
        return Err(text);
    }
    println!("{}", if gone.is_empty() && new.is_empty() { "Saved: Linux isn't set up yet, and gets its apps at setup." } else { &text });
    Ok(())
}

fn cli(args: &[String]) -> Result<(), String> {
    let mut cfg = Config::load();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let orb = || orb::require();
    match a.as_slice() {
        ["status"] => print_status(&cfg),
        ["setup", rest @ ..] => {
            let (mut desktop, mut extras) = (None, None);
            for pair in rest.chunks(2) {
                match pair {
                    ["--extras", e] => extras = Some(Config::parse(&format!("extras={e}")).extras),
                    ["--desktop", d] => desktop = Some(provision::Desktop::parse(d).ok_or("--desktop: gnome, kde or omarchy")?),
                    _ => return Err(USAGE.into()),
                }
            }
            let asked = extras.clone().unwrap_or_default();
            if !rest.is_empty() {
                cfg = Config::update(|c| {
                    desktop.into_iter().for_each(|d| c.set_desktop(d));
                    extras.into_iter().for_each(|e| c.extras = e);
                })?;
            }
            let t0 = std::time::Instant::now();
            app::log(&format!("== setup '{}' desktop={} extras={:?}", cfg.machine(), cfg.desktop.id(), cfg.extras));
            let r = app::setup(&orb()?, &cfg, &mut |ev| match ev {
                provision::Event::Step { index, total, title, skipped } => {
                    let msg = format!("[{:>4.0}s] {}/{} {}{}", t0.elapsed().as_secs_f64(), index + 1, total, title, if skipped { " (done)" } else { "" });
                    println!("{msg}");
                    app::log(&msg);
                }
                provision::Event::Line(l) => app::log(l),
                provision::Event::App(..) => {}
            });
            app::log(&format!("== setup result: {r:?}"));
            r?.warnings.iter().for_each(|w| println!("warning: {w}"));
            // a machine that was set up before goes by its own record: what is asked for now comes on top
            if !asked.is_empty() {
                change_apps(&orb()?, &asked.iter().map(String::as_str).collect::<Vec<_>>(), true)?;
            }
            println!("[{:>4.0}s] setup complete", t0.elapsed().as_secs_f64());
        }
        [what @ ("install" | "remove"), ids @ ..] if !ids.is_empty() && ids.iter().all(|id| provision::EXTRAS.iter().any(|e| e.0 == *id)) => {
            change_apps(&orb()?, ids, *what == "install")?
        }
        ["open"] => say(app::open_window(&orb()?, &cfg)?),
        ["close"] => app::close_window(&orb()?, &cfg)?,
        // For the e2e tests (scripts/e2e-clip.sh): the app's clipboard bridge without the app, on a private pasteboard
        ["clipboard"] if std::env::var("GNOMAC_PASTEBOARD").is_ok_and(|n| !n.is_empty()) => {
            static MAIN: std::sync::OnceLock<std::thread::Thread> = std::sync::OnceLock::new();
            MAIN.get_or_init(std::thread::current);
            clip::WAKE.get_or_init(|| || MAIN.get().unwrap().unpark());
            cfg.clipboard = true; // whatever the settings say about the user's
            loop {
                clip::tick(&cfg, true, false, true, |l| eprintln!("{l}"));
                std::thread::park_timeout(std::time::Duration::from_millis(500));
            }
        }
        ["update"] => {
            let r = app::update(&orb()?, &cfg, &mut |ev| match ev {
                provision::Event::Step { index, total, title, skipped } => {
                    println!("{}/{} {}{}", index + 1, total, title, if skipped { " (done)" } else { "" })
                }
                provision::Event::Line(l) => println!("{l}"),
                provision::Event::App(..) => {}
            })?;
            println!("{r}");
        }
        ["fullscreen"] => app::toggle_fullscreen(&orb()?, &cfg)?,
        ["chrome-import"] => chrome::profiles()?.iter().for_each(|(dir, name)| println!("{dir}\t{name}")),
        ["ssh-import"] => println!("imported {}", dotfiles::ssh(&orb()?, cfg.machine())?),
        ["gh-import"] => println!("imported {}", dotfiles::gh(&orb()?, cfg.machine())?),
        ["t3-import"] => println!("imported {}", t3::import(&orb()?, cfg.machine())?),
        ["chrome-import", profile] => println!("imported {}. {}", chrome::import(&orb()?, cfg.machine(), profile)?, chrome::GOOGLE_NOTE),
        ["start"] => drop(orb()?.run(&["start", cfg.machine()])?),
        ["stop"] => app::stop_machine(&orb()?, cfg.machine())?,
        ["snapshot", name @ ..] => {
            let mut v = vec!["snapshot", "create", cfg.machine()];
            v.extend(name.iter().copied());
            print!("{}", orb()?.run(&v)?);
        }
        ["snapshots"] => orb()?.snapshots(cfg.machine())?.iter().for_each(|s| println!("{}\t{}", s.name, s.created)),
        ["restore", name] => app::restore(&orb()?, cfg.machine(), name)?,
        ["export"] => println!("{}", app::export(&orb()?, cfg.machine())?.display()),
        ["delete"] => app::delete(&orb()?, cfg.machine())?,
        [kind @ ("camera" | "mic"), onoff @ ("on" | "off")] | ["set", kind @ ("camera" | "mic" | "passkey"), onoff @ ("on" | "off")] => {
            let k = match *kind {
                "camera" => bridge::Kind::Camera,
                "mic" => bridge::Kind::Mic,
                _ => bridge::Kind::Passkey,
            };
            app::set_bridge(&orb()?, &cfg, k, *onoff == "on")?
        }
        ["set", key, onoff @ ("on" | "off")] => {
            let p = app::PREFS.iter().find(|p| p.cli == *key).ok_or(USAGE)?;
            let c = Config::update(|c| *(p.field)(c) = *onoff == "on")?;
            // applied now in a running machine; else when the desktop next opens
            let o = orb()?;
            if p.in_guest && o.running(c.machine())? {
                say(app::apply_prefs(&o, &c, p.key)?);
            }
        }
        ["version" | "--version"] => println!("{}", env!("CARGO_PKG_VERSION")),
        ["help" | "--help" | "-h"] => println!("{USAGE}"),
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn print_status(cfg: &Config) {
    let s = app::status(cfg, true);
    println!("orbstack: {:?}", s.orb.as_ref().unwrap());
    match &s.machine {
        _ if s.unknown() => println!("machine: '{}' unknown", cfg.machine()),
        None => println!("machine: '{}' does not exist", cfg.machine()),
        Some(m) => println!("machine: {} {} ({} {}, {}), {} on disk", m.name, m.state, m.distro, m.version, cfg.desktop.name(), orb::human_bytes(m.disk_bytes)),
    }
    if let Some(r) = &s.setup {
        println!("setup: {}/{} steps current", r.done, r.total);
        println!("apps: {}", r.extras.join(", "));
        if let Some(d) = r.other {
            println!("setup: {}", provision::other_desktop(cfg.machine(), d, cfg.desktop));
        }
    }
    if s.viewer_stale() {
        println!("viewer: built for an older mutter: run `gnomac setup` to rebuild it");
    }
    let yes = |w: Option<bool>| w.map_or("unknown".into(), |w| w.to_string());
    println!("window: {}\ncamera bridge: {}\nmic bridge: {} (setting; the Gnomac app does the capture)", yes(s.window), cfg.camera, cfg.mic);
    s.snapshots.iter().flatten().for_each(|x| println!("snapshot: {} ({})", x.name, x.created));
    if let Some(e) = s.error {
        println!("error: {e}");
    }
}
