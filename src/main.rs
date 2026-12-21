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

const USAGE: &str = "gnomac: a GNOME (or KDE Plasma) desktop on your Mac, run by OrbStack.

With no arguments it opens the app (window + menu-bar item). Commands, for scripts and tests:
  status                    OrbStack, machine, setup and window state
  setup [--desktop gnome|kde] [--extras a,b]
                            create the machine if needed and provision it (extras: chrome, t3code).
                            --desktop switches to that desktop and its own machine (gnome / gnomac-kde)
  open | close              open / close the GNOME window
  update                    snapshot, then update Fedora packages and Flatpak apps (same Fedora release)
  fullscreen                switch the GNOME window in or out of macOS full screen (Control-Option-Command-F)
  start | stop              start / stop the machine
  chrome-import [PROFILE]   copy a Mac Chrome profile's logins, bookmarks and history into Linux Chrome
  t3-import                 copy the T3 web app's preferences (labs, threads, ...) into T3 Code in Linux
  ssh-import | gh-import    link the Mac's ~/.ssh into Linux | GitHub CLI settings and login
                            (no PROFILE: lists them; macOS asks before Gnomac reads Chrome's Keychain key)
  snapshot [NAME] | snapshots | restore NAME
  export                    full backup to ~/gnomac backups/
  delete                    delete the machine and all its files
  set camera|mic on|off      Mac camera/microphone into Linux; remembered, resumed when GNOME opens
  set immersive|keyboard|cmd-capture|dark|large-text|clipboard|autostart|launch-on-open|update-check on|off
Machine name: saved setting (default 'gnome', KDE 'gnomac-kde'); GNOMAC_MACHINE and GNOMAC_DESKTOP override them.";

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

fn cli(args: &[String]) -> Result<(), String> {
    let mut cfg = Config::load();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let st = || app::status(&cfg, true);
    let orb = || orb::require();
    match a.as_slice() {
        ["status"] => {
            let s = st();
            println!("orbstack: {:?}", s.orb.as_ref().unwrap());
            match &s.machine {
                None => println!("machine: '{}' does not exist", cfg.machine),
                Some(m) => {
                    println!("machine: {} {} ({} {}, {}), {} on disk", m.name, m.state, m.distro, m.version, cfg.desktop.name(), orb::human_bytes(m.disk_bytes))
                }
            }
            if let Some((d, t)) = s.setup {
                println!("setup: {d}/{t} steps current");
            }
            if s.viewer_stale {
                println!("viewer: built for an older mutter: run `gnomac setup` to rebuild it");
            }
            println!("window: {}\ncamera bridge: {}\nmic bridge: {} (setting; the Gnomac app does the capture)", s.window, cfg.camera, cfg.mic);
            s.snapshots.iter().for_each(|x| println!("snapshot: {} ({})", x.name, x.created));
            if let Some(e) = s.error {
                println!("error: {e}");
            }
        }
        ["setup", rest @ ..] => {
            for pair in rest.chunks(2) {
                match pair {
                    ["--extras", e] => cfg.extras = Config::parse(&format!("extras={e}")).extras,
                    ["--desktop", d] => cfg.set_desktop(provision::Desktop::parse(d).ok_or("--desktop: gnome or kde")?),
                    _ => return Err(USAGE.into()),
                }
            }
            if !rest.is_empty() {
                cfg.save()?;
                cfg = Config { desktop: cfg.desktop, machine: cfg.machine.clone(), ..Config::load() };
            }
            let t0 = std::time::Instant::now();
            app::log(&format!("== setup '{}' desktop={} extras={:?}", cfg.machine, cfg.desktop.id(), cfg.extras));
            let r = app::setup(&orb()?, &cfg, &mut |ev| match ev {
                provision::Event::Step { index, total, title, skipped } => {
                    let msg = format!("[{:>4.0}s] {}/{} {}{}", t0.elapsed().as_secs_f64(), index + 1, total, title, if skipped { " (done)" } else { "" });
                    println!("{msg}");
                    app::log(&msg);
                }
                provision::Event::Line(l) => app::log(l),
            });
            app::log(&format!("== setup result: {r:?}"));
            r?;
            println!("[{:>4.0}s] setup complete", t0.elapsed().as_secs_f64());
        }
        ["open"] => app::open_window(&orb()?, &cfg.machine)?,
        ["close"] => app::close_window(&orb()?, &cfg.machine)?,
        // For the e2e tests (scripts/e2e-clip.sh): the app's clipboard bridge without the app, on a private pasteboard
        ["clipboard"] if std::env::var("GNOMAC_PASTEBOARD").is_ok_and(|n| !n.is_empty()) => loop {
            clip::tick(&cfg, true, |l| eprintln!("{l}"));
            std::thread::sleep(std::time::Duration::from_millis(500));
        },
        ["update"] => {
            let r = app::update(&orb()?, &cfg, &mut |ev| match ev {
                provision::Event::Step { index, total, title, skipped } => {
                    println!("{}/{} {}{}", index + 1, total, title, if skipped { " (done)" } else { "" })
                }
                provision::Event::Line(l) => println!("{l}"),
            })?;
            println!("{r}");
        }
        ["fullscreen"] => app::toggle_fullscreen(&orb()?, &cfg.machine)?,
        ["chrome-import"] => chrome::profiles()?.iter().for_each(|(dir, name)| println!("{dir}\t{name}")),
        ["ssh-import"] => println!("imported {}", dotfiles::ssh(&orb()?, &cfg.machine)?),
        ["gh-import"] => println!("imported {}", dotfiles::gh(&orb()?, &cfg.machine)?),
        ["t3-import"] => println!("imported {}", t3::import(&orb()?, &cfg.machine)?),
        ["chrome-import", profile] => println!("imported {}", chrome::import(&orb()?, &cfg.machine, profile)?),
        ["start"] => drop(orb()?.run(&["start", &cfg.machine])?),
        ["stop"] => app::stop_machine(&orb()?, &cfg.machine)?,
        ["snapshot", name @ ..] => {
            let mut v = vec!["snapshot", "create", cfg.machine.as_str()];
            v.extend(name.iter().copied());
            print!("{}", orb()?.run(&v)?);
        }
        ["snapshots"] => orb()?.snapshots(&cfg.machine)?.iter().for_each(|s| println!("{}\t{}", s.name, s.created)),
        ["restore", name] => print!("{}", orb()?.run(&["snapshot", "restore", "-f", &cfg.machine, name])?),
        ["export"] => println!("{}", app::export(&orb()?, &cfg.machine)?.display()),
        ["delete"] => app::delete(&orb()?, &cfg.machine)?,
        [kind @ ("camera" | "mic"), onoff @ ("on" | "off")] | ["set", kind @ ("camera" | "mic"), onoff @ ("on" | "off")] => {
            let k = if *kind == "camera" { bridge::Kind::Camera } else { bridge::Kind::Mic };
            app::set_bridge(&orb()?, &mut cfg.clone(), k, *onoff == "on")?
        }
        ["set", key, onoff @ ("on" | "off")] => {
            let mut c = cfg.clone();
            let v = *onoff == "on";
            *(app::PREFS.iter().find(|p| p.1 == *key).ok_or(USAGE)?.2)(&mut c) = v;
            c.save()?;
            // prefs.sh only runs on a running machine (orbctl run would start a stopped one); setup applies them too
            let o = orb()?;
            if o.machine(&c.machine)?.is_some_and(|m| m.state == "running") {
                app::apply_prefs(&o, &c)?;
            }
        }
        ["help" | "--help" | "-h"] => println!("{USAGE}"),
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
