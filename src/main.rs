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
  machines                  all Linux machines on this Mac: folder, name, desktop, state
  status                    machine and setup
  setup [--desktop gnome|kde|omarchy] [--extras a,b]
                            create the machine if needed and provision it (extras: chrome, telegram, whatsapp, t3code; coding agents:
                            claude, codex, opencode, omp, agy; their desktop apps: codexapp, opencodeapp, agyapp).
                            --desktop: that desktop's machine (Omarchy installs apps itself). With --machine and a new name: another one
  rename NAME               call the machine something else; nothing in Linux changes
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
  set cmd-capture on|off    in full screen Cmd-Space, Cmd-Tab and the like go to Linux (needs Accessibility; on at first)
  set option-super on|off   Option is Linux's Super key instead of Cmd, which is then Alt (off at first)
  set immersive|keyboard|dark|large-text|clipboard|launch-on-open|update-check on|off
Commands are about the machine used last. Another one: gnomac --machine NAME COMMAND, with its name or its folder's.
For scripts, GNOMAC_MACHINE=FOLDER and GNOMAC_DESKTOP=gnome|kde|omarchy do the same; neither is saved.";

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
fn change_apps(o: &vm::Vm, cfg: &Config, ids: &[&str], install: bool) -> Result<(), String> {
    let done = if install { "installed" } else { "removed" };
    let (remove, add): (&[&str], &[&str]) = if install { (&[], ids) } else { (ids, &[]) };
    let (gone, new) = app::set_extras(o, cfg, remove, add, &mut |ev| match ev {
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
    let mut a: Vec<&str> = args.iter().map(String::as_str).collect();
    // a name, and the machine that has it
    let mut asked = None;
    if let ["--machine", name, ..] = a[..] {
        asked = Some((name, Config::find(name)?));
        a.drain(..2);
    }
    let mut cfg = match asked {
        None => Config::load(),
        Some((_, Some(ref c))) => c.clone(),
        Some((name, None)) if a.first() != Some(&"setup") => return Err(format!("there is no machine \"{name}\": gnomac machines lists them")),
        _ => Config::default(), // setup makes it
    };
    let vm = vm::require;
    match a.as_slice() {
        ["status"] => print_status(&cfg),
        ["machines"] => vm::files().machines()?.iter().for_each(|m| {
            let state = if m.problem.is_some() {
                "unreadable"
            } else if m.unfinished {
                "not finished"
            } else {
                &m.state
            };
            println!("{}\t{}\t{}\t{state}", m.name, m.called, m.desktop.id())
        }),
        ["rename", name] => app::rename(&cfg.machine, name)?,
        ["setup", rest @ ..] => {
            let (mut desktop, mut extras) = (None, None);
            for pair in rest.chunks(2) {
                match pair {
                    ["--extras", e] => extras = Some(Config::parse(&format!("extras={e}")).extras),
                    ["--desktop", d] => desktop = Some(provision::Desktop::parse(d).ok_or("--desktop: gnome, kde or omarchy")?),
                    _ => return Err(USAGE.into()),
                }
            }
            cfg = match asked {
                Some((_, Some(c))) if desktop.is_none_or(|d| d == c.desktop) => c,
                Some((_, Some(c))) => return Err(provision::other_desktop(&c.name, c.desktop, desktop.unwrap())),
                Some((name, None)) => Config::create(desktop.unwrap_or(cfg.desktop), name, None)?,
                None => app::machine_for(desktop)?,
            };
            let asked = extras.clone().unwrap_or_default();
            if let Some(e) = extras {
                cfg = Config::update(&cfg.machine, |c| c.extras = e)?;
            }
            let t0 = std::time::Instant::now();
            app::log(&format!("== setup '{}' desktop={} extras={:?}", cfg.machine, cfg.desktop.id(), cfg.extras));
            let r = app::setup(&vm()?, &cfg, &std::sync::atomic::AtomicBool::new(false), &mut |ev| match ev {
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
                change_apps(&vm()?, &cfg, &asked.iter().map(String::as_str).collect::<Vec<_>>(), true)?;
            }
            println!("[{:>4.0}s] setup complete", t0.elapsed().as_secs_f64());
        }
        [what @ ("install" | "remove"), ids @ ..] if !ids.is_empty() && ids.iter().all(|id| provision::EXTRAS.iter().any(|e| e.0 == *id)) => {
            change_apps(&vm()?, &cfg, ids, *what == "install")?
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
        ["ssh-import"] => println!("imported {}", dotfiles::ssh(&vm()?, &cfg.machine)?),
        ["gh-import"] => println!("imported {}", dotfiles::gh(&vm()?, &cfg.machine)?),
        ["t3-import"] => println!("imported {}", t3::import(&vm()?, &cfg.machine)?),
        ["chrome-import", profile] => println!("imported {}. {}", chrome::import(&vm()?, &cfg.machine, profile)?, chrome::GOOGLE_NOTE),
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
        ["stop" | "close"] => app::stop_machine(&vm()?, &cfg.machine)?,
        ["snapshot"] => println!("{}", app::snapshot(&vm()?, &cfg, None)?),
        ["snapshot", name] => println!("{}", app::snapshot(&vm()?, &cfg, Some(name))?),
        ["snapshots"] => vm()?.snapshots(&cfg.machine)?.iter().for_each(|s| println!("{}\t{}", s.name, s.created)),
        ["restore", name] => println!("restored; the disk as it was is snapshot {}", app::restore(&vm()?, &cfg.machine, name)?),
        ["delete"] => app::delete(&vm()?, &cfg.machine)?,
        ["set", key @ ("camera" | "mic" | "cmd-capture" | "option-super"), onoff @ ("on" | "off")] => {
            let p = app::PREFS.iter().find(|p| p.cli == *key).ok_or(USAGE)?;
            app::set_live(&vm()?, &cfg.machine, p.key, *onoff == "on")?
        }
        ["set", "passkey", onoff @ ("on" | "off")] => app::set_passkey(&vm()?, &cfg.machine, *onoff == "on")?,
        ["set", key, onoff @ ("on" | "off")] => {
            let p = app::PREFS.iter().find(|p| p.cli == *key).ok_or(USAGE)?;
            let c = Config::update(&cfg.machine, |c| *(p.field)(c) = *onoff == "on")?;
            // applied now in a running machine; else when the desktop next opens
            let o = vm()?;
            if p.in_guest && o.running(&c.machine)? {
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
        _ if s.unknown() => println!("machine: '{}' unknown", cfg.machine),
        None => println!("machine: '{}' does not exist", cfg.machine),
        Some(m) => println!("machine: {} {} ({} {}, {}), {} on disk", m.name, m.state, m.distro, m.version, cfg.desktop.name(), vm::human_bytes(m.disk_bytes)),
    }
    println!("name: {}", cfg.name);
    println!("camera: {}, microphone: {}", if cfg.camera { "on" } else { "off" }, if cfg.mic { "on" } else { "off" });
    if let Some(r) = &s.setup {
        println!("setup: {}/{} steps current", r.done, r.total);
        println!("apps: {}", r.extras.join(", "));
        if let Some(d) = r.other {
            println!("setup: {}", provision::other_desktop(&cfg.machine, d, cfg.desktop));
        }
    }
    s.snapshots.iter().flatten().for_each(|x| println!("snapshot: {} ({})", x.name, x.created));
    if let Some(e) = s.error {
        println!("error: {e}");
    }
}
