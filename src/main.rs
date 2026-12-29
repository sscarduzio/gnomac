mod app;
mod bridge;
mod chrome;
mod dotfiles;
mod first;
mod gui;
mod keyboard;
mod provision;
mod t3;
mod vm;

use app::Config;

const USAGE: &str = "gnomac: a GNOME (or KDE Plasma, or as an experiment Omarchy) desktop on your Mac.

With no arguments it opens the app (window + menu-bar item). Commands, for scripts and tests:
  version                   Gnomac's version
  status                    machine and setup
  setup [--desktop gnome|kde|omarchy] [--extras a,b]
                            create the machine if needed and provision it (extras: chrome, telegram, whatsapp, t3code; coding agents:
                            claude, codex, opencode, omp, agy; their desktop apps: codexapp, opencodeapp, agyapp).
                            --desktop switches to that desktop and its own machine (gnome / gnomac-kde / gnomac-omarchy; Omarchy installs apps itself)
  open | close              start Linux and show its window / shut it down: its programs ask about unsaved work first
  update                    snapshot (Linux restarts for it), then update Fedora packages and Flatpak apps (same Fedora release), or Omarchy its way
  fullscreen                switch the desktop's window in or out of macOS full screen (Control-Option-Command-F)
  install APP... | remove APP...  those apps, in Linux
  start | stop              the same, but start leaves the window where it is
  chrome-import [PROFILE]   copy a Mac Chrome profile's logins, bookmarks and history into Linux Chrome
  t3-import                 copy the T3 web app's preferences (labs, threads, ...) into T3 Code in Linux
  ssh-import | gh-import    copy the Mac's ~/.ssh into Linux | GitHub CLI settings and login
                            (no PROFILE: lists them; macOS asks before Gnomac reads Chrome's Keychain key)
  snapshot [NAME] | snapshots | restore NAME
                            Linux shuts down for them, and comes back after a snapshot
  delete                    delete the machine and all its files
  set passkey on|off        sign in to websites in Linux Chrome with a passkey on your phone
  set camera|mic on|off      let Linux programs use the Mac's camera or microphone (off at first)
  set immersive|keyboard|dark|large-text|clipboard|launch-on-open|update-check on|off
GNOMAC_DESKTOP and GNOMAC_MACHINE choose another desktop or machine for one command; neither is saved.";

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
fn change_apps(o: &vm::Vm, ids: &[&str], install: bool) -> Result<(), String> {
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
    let vm = vm::require;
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
            let r = app::setup(&vm()?, &cfg, &mut |ev| match ev {
                provision::Event::Step { index, total, title, skipped } => {
                    let msg = format!("[{:>4.0}s] {}/{} {}{}", t0.elapsed().as_secs_f64(), index + 1, total, title, if skipped { " (done)" } else { "" });
                    println!("{msg}");
                    app::log(&msg);
                }
                provision::Event::Making(l) => {
                    println!("{l}");
                    app::log(l);
                }
                provision::Event::Line(l) => app::log(l),
                provision::Event::Percent(_) | provision::Event::App(..) => {}
            });
            app::log(&format!("== setup result: {r:?}"));
            r?.warnings.iter().for_each(|w| println!("warning: {w}"));
            // a machine that was set up before goes by its own record: what is asked for now comes on top
            if !asked.is_empty() {
                change_apps(&vm()?, &asked.iter().map(String::as_str).collect::<Vec<_>>(), true)?;
            }
            println!("[{:>4.0}s] setup complete", t0.elapsed().as_secs_f64());
        }
        [what @ ("install" | "remove"), ids @ ..] if !ids.is_empty() && ids.iter().all(|id| provision::EXTRAS.iter().any(|e| e.0 == *id)) => {
            change_apps(&vm()?, ids, *what == "install")?
        }
        ["open"] => app::open_window(&vm()?, &cfg)?,
        ["update"] => {
            let r = app::update(&vm()?, &cfg, &mut |ev| match ev {
                provision::Event::Step { index, total, title, skipped } => {
                    println!("{}/{} {}{}", index + 1, total, title, if skipped { " (done)" } else { "" })
                }
                provision::Event::Line(l) | provision::Event::Making(l) => println!("{l}"),
                provision::Event::Percent(_) | provision::Event::App(..) => {}
            })?;
            println!("{r}");
        }
        ["fullscreen"] => app::toggle_fullscreen(&vm()?, &cfg)?,
        ["chrome-import"] => chrome::profiles()?.iter().for_each(|(dir, name)| println!("{dir}\t{name}")),
        ["ssh-import"] => println!("imported {}", dotfiles::ssh(&vm()?, cfg.machine())?),
        ["gh-import"] => println!("imported {}", dotfiles::gh(&vm()?, cfg.machine())?),
        ["t3-import"] => println!("imported {}", t3::import(&vm()?, cfg.machine())?),
        ["chrome-import", profile] => println!("imported {}. {}", chrome::import(&vm()?, cfg.machine(), profile)?, chrome::GOOGLE_NOTE),
        ["start"] => app::boot(&vm()?, &cfg)?,
        // not for people: what `start` leaves behind, until Linux is off
        ["watch", machine, full @ ..] => {
            let (vm, machine, full) = (vm()?, machine.to_string(), full == ["full"]);
            std::thread::spawn(move || {
                let code = vm.watch(&machine, full).inspect_err(|e| app::log(&format!("'{machine}' did not start: {e}")));
                std::process::exit(code.map_or(1, |c| c.unwrap_or(vm::KILLED)))
            });
            keyboard::watch(app::layout_changed)
        }
        ["keys"] => {
            let (name, text) = keyboard::symbols().ok_or("macOS names no keyboard layout")?;
            print!("{name}\n{text}");
        }
        ["stop" | "close"] => app::stop_machine(&vm()?, cfg.machine())?,
        ["snapshot"] => println!("{}", app::snapshot(&vm()?, &cfg, None)?),
        ["snapshot", name] => println!("{}", app::snapshot(&vm()?, &cfg, Some(name))?),
        ["snapshots"] => vm()?.snapshots(cfg.machine())?.iter().for_each(|s| println!("{}\t{}", s.name, s.created)),
        ["restore", name] => println!("restored; the disk as it was is snapshot {}", app::restore(&vm()?, cfg.machine(), name)?),
        ["delete"] => app::delete(&vm()?, cfg.machine())?,
        ["set", "camera", onoff @ ("on" | "off")] => app::set_media(&vm()?, "camera", *onoff == "on")?,
        ["set", "mic", onoff @ ("on" | "off")] => app::set_media(&vm()?, "mic", *onoff == "on")?,
        ["set", "passkey", onoff @ ("on" | "off")] => app::set_passkey(&vm()?, &cfg, *onoff == "on")?,
        ["set", key, onoff @ ("on" | "off")] => {
            let p = app::PREFS.iter().find(|p| p.cli == *key).ok_or(USAGE)?;
            let c = Config::update(|c| *(p.field)(c) = *onoff == "on")?;
            // applied now in a running machine; else when the desktop next opens
            let o = vm()?;
            if p.in_guest && o.running(c.machine())? {
                app::apply_prefs(&o, &c, p.key)?;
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
    if let Some(Err(e)) = &s.vm {
        println!("error: {e}");
    }
    match &s.machine {
        _ if s.unknown() => println!("machine: '{}' unknown", cfg.machine()),
        None => println!("machine: '{}' does not exist", cfg.machine()),
        Some(m) => println!("machine: {} {} ({} {}, {}), {} on disk", m.name, m.state, m.distro, m.version, cfg.desktop.name(), vm::human_bytes(m.disk_bytes)),
    }
    println!("camera: {}, microphone: {}", if cfg.camera { "on" } else { "off" }, if cfg.mic { "on" } else { "off" });
    if let Some(r) = &s.setup {
        println!("setup: {}/{} steps current", r.done, r.total);
        println!("apps: {}", r.extras.join(", "));
        if let Some(d) = r.other {
            println!("setup: {}", provision::other_desktop(cfg.machine(), d, cfg.desktop));
        }
    }
    s.snapshots.iter().flatten().for_each(|x| println!("snapshot: {} ({})", x.name, x.created));
    if let Some(e) = s.error {
        println!("error: {e}");
    }
}
