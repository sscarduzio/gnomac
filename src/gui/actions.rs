//! What the window's controls do, and its periodic redraw.
use super::*;

impl Controller {
    pub(super) fn mtm(&self) -> MainThreadMarker {
        MainThreadMarker::from(self)
    }

    pub(super) fn show(&self) {
        if let Some(w) = &self.ivars().borrow().window {
            w.makeKeyAndOrderFront(None);
        }
        NSApplication::sharedApplication(self.mtm()).activate();
    }

    pub(super) fn show_page(&self, i: usize) {
        let mut ui = self.ivars().borrow_mut();
        ui.current = i;
        for (n, p) in ui.pages.iter().enumerate() {
            p.setHidden(n != i);
        }
        if let Some(t) = &ui.page_title {
            t.setStringValue(&ns(PAGES[i].0));
        }
        for (n, (b, l)) in ui.sidebar.iter().enumerate() {
            let on = n == i;
            let (fill, text) = if on { (NSColor::controlAccentColor(), NSColor::whiteColor()) } else { (NSColor::clearColor(), NSColor::labelColor()) };
            style(b, &fill, 8.0, false);
            l.setTextColor(Some(&text));
        }
    }

    /// A newer Gnomac changed setup and the running machine was set up by an older one (some steps current, not
    /// all): ask once per launch, then run only the changed steps and restart GNOME if it was open.
    pub(super) fn offer_setup_upgrade(&self) {
        if UPGRADE_ASKED.load(Ordering::SeqCst) {
            return;
        }
        let (st, busy) = shared(|s| (s.status.clone(), s.busy.is_some()));
        let Some(st) = st else { return };
        let Some((done, total)) = st.setup else { return };
        // only after an app update: drift on the same version (a mutter update) shows in the status instead
        if busy || !st.running() || done == 0 || done == total || st.setup_by.as_deref() == Some(env!("CARGO_PKG_VERSION")) {
            return;
        }
        UPGRADE_ASKED.store(true, Ordering::SeqCst);
        self.show();
        let a = NSAlert::new(self.mtm());
        a.setMessageText(&ns(&format!("Update the {} machine for this version of Gnomac?", dname())));
        a.setInformativeText(&ns(&format!(
            "This version of Gnomac changes how the machine \"{}\" is set up ({done} of {total} setup steps are current). \
             Updating runs only the changed steps, usually in seconds. If the desktop is open, it then restarts: save your \
             work in open apps first.\n\nLater: Gnomac asks again next time, or use Repair in Settings → Machine.",
            cfg().machine
        )));
        a.addButtonWithTitle(&ns("Update Now"));
        a.addButtonWithTitle(&ns("Later"));
        if a.runModal() != NSAlertFirstButtonReturn {
            log("setup upgrade: later");
            return;
        }
        let reopen = st.window;
        work("Updating the machine's setup", move || {
            let r = setup_then(false)?;
            if reopen {
                let (o, m) = (orb::require()?, cfg().machine);
                app::close_window(&o, &m)?;
                app::open_window(&o, &m)?;
            }
            Ok(r)
        });
    }

    pub(super) fn handle(&self, tag: isize) {
        let mtm = self.mtm();
        let mut c = cfg();
        let st = shared(|s| s.status.clone()).unwrap_or_default();
        let m = c.machine.clone();
        let orb = st.orb();
        macro_rules! with_orb {
            ($what:expr, |$o:ident, $m:ident| $body:expr) => {{
                if let Some($o) = orb.clone() {
                    let $m = m.clone();
                    work($what, move || $body);
                }
            }};
        }
        match tag {
            act::LAUNCH => match &st.orb {
                Some(Detect::Ready { .. }) if st.set_up() => with_orb!(&format!("Opening {}", dname()), |o, m| app::open_window(&o, &m).map(|_| String::new())),
                Some(Detect::Ready { .. }) => work(&format!("Setting up {}", dname()), || setup_then(true)),
                _ => {
                    app::open([orb::DOWNLOAD_URL]);
                }
            },
            act::REPAIR => work("Checking the setup", || setup_then(false)),
            act::UPDATE => work("Updating the system", || {
                let o = orb::require()?;
                app::update(&o, &cfg(), &mut |ev| match ev {
                    provision::Event::Step { index, total, title, .. } => {
                        shared(|s| s.message = format!("Updating, then checking setup {} of {total}: {title}", index + 1))
                    }
                    provision::Event::Line(l) => {
                        log(l);
                        shared(|s| s.message = format!("Updating: {}", l.chars().take(80).collect::<String>()));
                    }
                })
            }),
            act::CHROME_IMPORT => {
                if let Some(p) = chrome_profile_picker(MainThreadMarker::from(self)) {
                    with_orb!("Importing from Mac Chrome", |o, m| crate::chrome::import(&o, &m, &p).map(|s| format!("Imported {s}. Open Chrome in Linux.")))
                }
            }
            act::SSH_IMPORT => with_orb!("Linking SSH keys", |o, m| crate::dotfiles::ssh(&o, &m).map(|s| format!("Imported {s}."))),
            act::GH_IMPORT => {
                if confirm(
                    MainThreadMarker::from(self),
                    "Import GitHub CLI",
                    "Installs gh in Linux, copies your gh settings, and signs it in to github.com \
                    with your Mac's gh login. macOS asks whether Gnomac may read that login from your Keychain: allow it. In Linux the \
                    login is kept by gh (in the keyring, or its config file).",
                    "Import",
                ) {
                    with_orb!("Importing GitHub CLI", |o, m| crate::dotfiles::gh(&o, &m).map(|s| format!("Imported {s}.")))
                }
            }
            act::T3_IMPORT => {
                let mtm = MainThreadMarker::from(self);
                if let Err(e) = crate::chrome::profiles()
                    && e == crate::chrome::BLOCKED
                {
                    return guide_full_disk_access(mtm, act::T3_IMPORT);
                }
                if confirm(
                    mtm,
                    "Import from Mac T3",
                    "Copies your T3 web app preferences (app.t3.codes in Mac Chrome): labs, threads, composer, \
                    sidebar, fonts and more, into T3 Code in Linux. Quit T3 Code in Linux first. The old settings stay as \
                    client-settings.json.before-import.\n\nModels and providers live on the T3 server you connect to and come with it.",
                    "Import",
                ) {
                    with_orb!("Importing T3 settings", |o, m| crate::t3::import(&o, &m).map(|s| format!("Imported {s}. Open T3 Code in Linux.")))
                }
            }
            act::FULLSCREEN if !ax::trusted() => {
                // Real macOS full screen needs Accessibility; without it, say how to do it by hand.
                if confirm(
                    MainThreadMarker::from(self),
                    &format!("Make {} full screen from the Mac", dname()),
                    "OrbStack's window has no full screen command of its own, so Gnomac switches it through Accessibility. \
                     Turn Gnomac on in System Settings → Privacy & Security → Accessibility, then try again. Immersive Mode \
                     then also opens the desktop in full screen.",
                    "Allow Accessibility…",
                ) {
                    ax::ask_permission();
                }
            }
            act::FULLSCREEN => with_orb!("Switching full screen", |o, m| app::toggle_fullscreen(&o, &m).map(|_| String::new())),
            act::CLOSE => with_orb!(&format!("Closing {}", dname()), |o, m| app::close_window(&o, &m).map(|_| format!("{} closed.", dname()))),
            act::START_STOP if st.running() => with_orb!("Stopping the machine", |o, m| app::stop_machine(&o, &m).map(|_| "Machine stopped.".into())),
            act::START_STOP => with_orb!("Starting the machine", |o, m| o.run(&["start", &m]).map(|_| "Machine started.".into())),
            act::DELETE => {
                let text =
                    format!("Everything inside '{m}' is lost: installed apps, settings and the Linux home, and its snapshots. Your Mac files are not touched.");
                if confirm(mtm, &format!("Delete the machine '{m}'?"), &text, "Delete") {
                    with_orb!("Deleting the machine", |o, m| app::delete(&o, &m).map(|_| "Machine deleted.".into()));
                }
            }
            act::FINDER => app::open([orb::mac_dir_of(&m)]),
            act::DOWNLOAD => {
                app::open([app::RELEASES]);
            }
            act::LOG => {
                app::open([std::ffi::OsStr::new("-a"), "Console".as_ref(), app::log_path().as_os_str()]);
            }
            act::SNAPSHOT => with_orb!("Taking a snapshot", |o, m| o.run(&["snapshot", "create", &m]).map(|_| "Snapshot taken.".into())),
            act::RESTORE => {
                // the menu lists st.snapshots newest first (see redraw); by index, not by parsing its title
                let i = self.ivars().borrow().snapshots.as_ref().map(|p| p.indexOfSelectedItem()).unwrap_or(-1);
                let Some(name) = usize::try_from(i).ok().and_then(|i| st.snapshots.iter().rev().nth(i)).map(|s| s.name.clone()) else { return };
                let text = format!(
                    "The machine stops, and everything in it is replaced by '{name}'. Changes since then are lost (take a snapshot first to keep them)."
                );
                if confirm(mtm, &format!("Restore '{m}' from '{name}'?"), &text, "Restore") {
                    with_orb!("Restoring the snapshot", |o, m| o
                        .run(&["snapshot", "restore", "-f", &m, &name])
                        .map(|_| "Restored. Launch the desktop to start it.".into()));
                }
            }
            act::EXPORT => with_orb!("Exporting a full backup (the machine pauses meanwhile)", |o, m| {
                let f = app::export(&o, &m)?;
                app::open([app::backup_dir()]);
                Ok(format!("Backup written: {}", f.display()))
            }),
            act::CAMERA | act::MIC => {
                let k = if tag == act::CAMERA { Kind::Camera } else { Kind::Mic };
                let on = if k == Kind::Camera { st.camera } else { st.mic };
                with_orb!(if on { "Turning the bridge off" } else { "Turning the bridge on" }, |o, _m| {
                    let mut c = cfg();
                    app::set_bridge(&o, &mut c, k, !on)?;
                    Ok(if on { "Bridge off.".into() } else { "Bridge on. macOS asks once for camera/microphone permission for Gnomac.".into() })
                })
            }
            t if (act::PREF..act::PREF + app::PREFS.len() as isize).contains(&t) => {
                *(app::PREFS[(t - act::PREF) as usize].2)(&mut c) ^= true;
                if let Err(e) = c.save() {
                    shared(|s| s.message = format!("⚠️ Settings not saved: {e}"));
                }
                if tag == pref("cmd_capture") && c.cmd_capture && !ax::trusted() {
                    ax::ask_permission();
                }
                if tag == pref("update_check") {
                    REFRESH.store(true, Ordering::SeqCst);
                } else if tag != pref("launch_on_open") && tag != pref("cmd_capture") && tag != pref("clipboard") && st.running() {
                    with_orb!("Applying", |o, _m| app::apply_prefs(&o, &c).map(|_| String::new()));
                }
            }
            act::DESKTOP => {
                let i = self.ivars().borrow().desktop.as_ref().map(|p| p.indexOfSelectedItem()).unwrap_or(-1);
                let Some(d) = usize::try_from(i).ok().and_then(|i| crate::provision::DESKTOPS.get(i)) else { return };
                c.set_desktop(*d);
                if let Err(e) = c.save() {
                    shared(|s| s.message = format!("⚠️ Settings not saved: {e}"));
                }
                shared(|s| {
                    s.status = None; // the other machine's: "Launch" must not show until the new one is known
                    s.message = format!("{}: machine '{}'.", d.name(), c.machine);
                });
                REFRESH.store(true, Ordering::SeqCst);
            }
            act::LOGIN => {
                if let Err(e) = app::set_login_item(!st.login_item) {
                    shared(|s| s.message = format!("⚠️ {e}"));
                }
                REFRESH.store(true, Ordering::SeqCst);
            }
            act::RESOURCES => self.configure_resources(st.resources.unwrap_or_default(), st.running()),
            act::SHOW_WINDOW => self.show(),
            t if (act::EXTRA..act::EXTRA + EXTRAS.len() as isize).contains(&t) => {
                let id = EXTRAS[(t - act::EXTRA) as usize].0;
                let adding = !c.extras.iter().any(|e| e == id);
                if adding {
                    c.extras.push(id.to_string())
                } else {
                    c.extras.retain(|e| e != id)
                }
                if let Err(e) = c.save() {
                    shared(|s| s.message = format!("⚠️ Settings not saved: {e}"));
                }
                if adding && st.machine.is_some() {
                    work("Installing", || setup_then(false));
                }
                REFRESH.store(true, Ordering::SeqCst);
            }
            _ => {}
        }
        self.redraw();
    }

    pub(super) fn configure_resources(&self, cur: Resources, running: bool) {
        let mtm = self.mtm();
        let popup = |items: Vec<String>, sel: usize| {
            let p = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), NSRect::ZERO, false);
            items.iter().for_each(|i| p.addItemWithTitle(&ns(i)));
            p.selectItemAtIndex(sel as isize);
            p
        };
        let idx = |v: &[u64], x: u64| v.iter().position(|y| *y == x).unwrap_or(0);
        let cpu = popup(CPU.iter().map(|c| if *c == 0 { "Automatic".into() } else { format!("{c} cores") }).collect(), idx(CPU, cur.cpu));
        let mem = popup(MEM_GB.iter().map(|g| if *g == 0 { "Automatic".into() } else { format!("{g} GiB") }).collect(), idx(MEM_GB, cur.memory_mib / 1024));
        let disk = popup(DISK_GB.iter().map(|g| if *g == 0 { "No limit".into() } else { format!("{g} GiB") }).collect(), idx(DISK_GB, cur.disk_bytes >> 30));
        let col = |l: &str, p: &NSPopUpButton| vstack(mtm, &[&label(mtm, l, 11.0, false, Some(NSColor::secondaryLabelColor())), p], 4.0);
        let acc = hstack(mtm, &[&col("Processor", &cpu), &col("Memory", &mem), &col("Disk limit", &disk)], 12.0);
        acc.setFrameSize(NSSize::new(380.0, 50.0));
        let a = NSAlert::new(mtm);
        a.setMessageText(&ns("Machine resources"));
        a.setInformativeText(&ns(
            "Limits for this Linux machine inside OrbStack. Automatic shares what OrbStack has. Changes apply when the machine restarts.",
        ));
        a.setAccessoryView(Some(&acc));
        a.addButtonWithTitle(&ns(if running { "Save and Restart" } else { "Save" }));
        a.addButtonWithTitle(&ns("Cancel"));
        if a.runModal() != NSAlertFirstButtonReturn {
            return;
        }
        let r = Resources {
            cpu: CPU[cpu.indexOfSelectedItem().max(0) as usize],
            memory_mib: MEM_GB[mem.indexOfSelectedItem().max(0) as usize] * 1024,
            disk_bytes: DISK_GB[disk.indexOfSelectedItem().max(0) as usize] << 30,
        };
        let Some(o) = orb::detect_orb() else { return };
        let m = cfg().machine;
        work("Saving resources", move || {
            o.set_resources(&m, r)?;
            if running {
                o.run(&["restart", &m])?;
            }
            Ok("Resources saved.".into())
        });
    }

    pub(super) fn redraw(&self) {
        let ui = self.ivars().borrow();
        let (st, busy, progress, message, update) = shared(|s| (s.status.clone(), s.busy.clone(), s.progress, s.message.clone(), s.update.clone()));
        let c = Config::load();
        let st = st.unwrap_or_default();
        let ready = st.orb().is_some();
        let exists = st.machine.is_some();
        let running = st.running();
        let set_up = st.set_up();
        let idle = busy.is_none();

        // hero
        let status = if !message.is_empty() && (busy.is_some() || message.starts_with('⚠')) {
            message.clone()
        } else {
            match &st.orb {
                None => "Checking for OrbStack…".into(),
                Some(Detect::NotInstalled) => "Needs OrbStack, the free Linux runtime for Macs. Install it, open it once, and come back.".into(),
                Some(Detect::TooOld(v)) => {
                    format!("OrbStack {v} is too old: {} or newer adds the GPU and Linux windows. Update it from its menu.", orb::min_version())
                }
                Some(Detect::NoCli) => "OrbStack's command-line tool is missing: reinstall OrbStack.".into(),
                Some(Detect::Ready { .. }) if st.window => format!("{} is open", c.desktop.name()),
                Some(Detect::Ready { .. }) if !exists => format!("Not set up yet: one click installs {} (about 5–10 minutes)", c.desktop.name()),
                Some(Detect::Ready { .. }) if running && st.viewer_stale => "Fedora updated GNOME's window system: Repair to rebuild the viewer".into(),
                Some(Detect::Ready { .. }) if running && !set_up => "Setup incomplete or outdated: click to finish it".into(),
                Some(Detect::Ready { .. }) => "Ready to launch".into(),
            }
        };
        let detail = match (&st.orb, &st.machine) {
            (Some(Detect::Ready { version, .. }), Some(mm)) => format!(
                "{}Fedora {} · machine '{}' · OrbStack {version}{}",
                st.gnome_version.as_ref().map(|v| format!("{} {v} · ", c.desktop.name())).unwrap_or_default(),
                mm.version,
                mm.name,
                update.as_ref().map(|v| format!(" · Gnomac {v} is available: Settings → Startup")).unwrap_or_default()
            ),
            (Some(Detect::Ready { version, .. }), None) => format!("{} on Fedora · OrbStack {version}", c.desktop.name()),
            _ => format!("{} on Fedora, run by OrbStack", c.desktop.name()),
        };
        let machine_line = match &st.machine {
            None => format!("'{}' does not exist yet", c.machine),
            Some(mm) => {
                format!("{} · Fedora {} · {} on disk", if running { "Running" } else { mm.state.as_str() }, mm.version, orb::human_bytes(mm.disk_bytes))
            }
        };
        let keyboard = match (&st.mac_layout, c.keyboard_match) {
            (_, false) => "Off: Linux keeps its own layout".to_string(),
            (Some(n), true) => match app::xkb_for_mac_layout(n) {
                Some((_, name)) => format!("Linux types like this Mac: {name} (Mac variant)"),
                None => format!("The Mac's layout ({n}) has no Linux match yet; Linux keeps its own"),
            },
            (None, true) => "Follows the Mac's keyboard layout".into(),
        };
        let snaps = match st.snapshots.len() {
            0 => "Instant copy-on-write snapshots. None yet.".to_string(),
            n => format!("{n} snapshot{}; latest {}", if n == 1 { "" } else { "s" }, st.snapshots.last().map(|s| s.created.as_str()).unwrap_or("")),
        };
        let setup = match st.setup {
            Some((d, t)) if d == t => format!("All {t} setup steps current"),
            Some((d, t)) => format!("{d} of {t} setup steps current"),
            None if exists => "Start the machine to check".into(),
            None => "Not set up".into(),
        };
        let host = format!("{}.orb.local: Linux services are reachable from the Mac by this name", c.machine);
        let ip =
            st.machine.as_ref().map(|m| if m.ip4.is_empty() { "No address (machine stopped)".into() } else { format!("IPv4 {}", m.ip4) }).unwrap_or_default();
        for (k, l) in &ui.labels {
            let t = match *k {
                lbl::STATUS => status.as_str(),
                lbl::DETAIL => detail.as_str(),
                lbl::KEYBOARD => keyboard.as_str(),
                lbl::CMD => &keys::tap::status(&c),
                lbl::MACHINE => machine_line.as_str(),
                lbl::SNAPSHOTS => snaps.as_str(),
                lbl::SETUP => setup.as_str(),
                lbl::HOST => host.as_str(),
                lbl::IP => ip.as_str(),
                lbl::RESOURCES => &resources_text(st.resources),
                lbl::LINUX_FILES => &format!("~/OrbStack/{} on the Mac", c.machine),
                lbl::NEW_VERSION => &match (&update, c.update_check) {
                    (Some(v), _) => format!("Gnomac {v} is available (you have {}).", env!("CARGO_PKG_VERSION")),
                    (None, true) => format!("Gnomac {} is the latest version.", env!("CARGO_PKG_VERSION")),
                    (None, false) => format!("Gnomac {}. Checking is off.", env!("CARGO_PKG_VERSION")),
                },
                _ => continue,
            };
            if l.stringValue().to_string() != t {
                l.setStringValue(&ns(t));
            }
        }
        if let Some(b) = &ui.launch {
            let (title, icon) = match &st.orb {
                Some(Detect::Ready { .. }) if st.window => ("Show", "macwindow"),
                Some(Detect::Ready { .. }) if set_up || (exists && !running) => ("Launch", "play.fill"),
                Some(Detect::Ready { .. }) => ("Set Up", "arrow.down.circle.fill"),
                _ => ("Get OrbStack", "arrow.up.right.square.fill"),
            };
            b.setTitle(&ns(&if title == "Get OrbStack" { title.into() } else { format!("{title} {}", c.desktop.name()) }));
            b.setImage(symbol(icon, 14.0).as_deref());
            b.setEnabled(idle);
        }
        if let Some(bar) = &ui.bar {
            bar.setHidden(progress.is_none());
            bar.setDoubleValue(progress.unwrap_or(0.0) * 100.0);
        }
        let on = |k: isize| match k {
            k if (act::PREF..act::PREF + app::PREFS.len() as isize).contains(&k) => c.get(app::PREFS[(k - act::PREF) as usize].0),
            act::LOGIN => st.login_item,
            act::CAMERA => st.camera,
            act::MIC => st.mic,
            k => EXTRAS.get((k - act::EXTRA) as usize).is_some_and(|(id, _)| c.extras.iter().any(|e| e == id)),
        };
        for (k, sw) in &ui.switches {
            sw.setState(if on(*k) { NSControlStateValueOn } else { NSControlStateValueOff });
            let bridge = *k == act::CAMERA || *k == act::MIC;
            sw.setEnabled(
                idle && (*k == act::LOGIN || *k == pref("launch_on_open") || *k == pref("update_check") || ready) && (!bridge || (running && set_up)),
            );
        }
        for (k, b) in &ui.buttons {
            let en = match *k {
                act::LOG | act::FINDER => *k == act::LOG || exists,
                act::START_STOP => {
                    b.setTitle(&ns(if running { "Stop" } else { "Start" }));
                    ready && idle && exists
                }
                act::RESTORE => ready && idle && !st.snapshots.is_empty(),
                act::CLOSE => ready && idle && st.window,
                act::REPAIR => ready && idle,
                act::DOWNLOAD => update.is_some(),
                _ => ready && idle && exists,
            };
            b.setEnabled(en);
        }
        for (k, it) in &ui.menu {
            let (en, state) = match *k {
                act::LAUNCH => (ready && idle, false),
                act::CLOSE | act::FULLSCREEN => (ready && idle && st.window, false),
                act::UPDATE => (idle && running && set_up, false),
                act::CAMERA => (idle && running && set_up, st.camera),
                act::MIC => (idle && running && set_up, st.mic),
                _ => (true, false),
            };
            it.setEnabled(en);
            it.setState(if state { NSControlStateValueOn } else { NSControlStateValueOff });
        }
        // labels naming the desktop
        for (k, it) in &ui.menu {
            match *k {
                act::LAUNCH => it.setTitle(&ns(&format!("Launch {}", c.desktop.name()))),
                act::CLOSE => it.setTitle(&ns(&format!("Close {}", c.desktop.name()))),
                _ => {}
            }
        }
        for (_, b) in ui.buttons.iter().filter(|(k, _)| *k == act::CLOSE) {
            b.setTitle(&ns(&format!("Close {}", c.desktop.name())));
        }
        if let Some(p) = &ui.desktop {
            p.selectItemAtIndex(crate::provision::DESKTOPS.iter().position(|d| *d == c.desktop).unwrap_or(0) as isize);
            p.setEnabled(idle);
        }
        if let Some(p) = &ui.snapshots {
            let mut names: Vec<String> = st.snapshots.iter().rev().map(|s| format!("{}  ({})", s.name, s.created)).collect();
            if names.is_empty() {
                names.push("No snapshots".into());
            }
            let cur: Vec<String> = (0..p.numberOfItems()).map(|i| p.itemTitleAtIndex(i).to_string()).collect();
            if cur != names {
                p.removeAllItems();
                names.iter().for_each(|n| p.addItemWithTitle(&ns(n)));
            }
            p.setEnabled(!st.snapshots.is_empty());
        }
    }
}

/// Which Mac Chrome profile to import (its folder name), after saying what the import does. None: cancelled, or
/// nothing to import (the user was told).
fn chrome_profile_picker(mtm: MainThreadMarker) -> Option<String> {
    let profiles = crate::chrome::profiles();
    let a = NSAlert::new(mtm);
    a.setMessageText(&ns("Import from Mac Chrome"));
    let profiles = match profiles {
        Ok(p) if !p.is_empty() => p,
        Err(e) if e == crate::chrome::BLOCKED => {
            guide_full_disk_access(mtm, act::CHROME_IMPORT);
            return None;
        }
        r => {
            a.setInformativeText(&ns(r.err().as_deref().unwrap_or("No Chrome profile found on this Mac.")));
            a.runModal();
            return None;
        }
    };
    a.setInformativeText(&ns("Copies the profile's cookies (your signed-in sessions), saved passwords, bookmarks and history into Chrome \
        in Linux, replacing what is there (kept as \"…before-import\" files). Quit Chrome in Linux first; Mac Chrome can stay open.\n\n\
        macOS asks whether Gnomac may use Chrome's key from your Keychain: allow it. In Linux, the imported passwords and \
        cookies are protected only by the machine's file permissions (Linux Chrome's built-in key), not by a keyring.\n\n\
        Some sites tie a sign-in to the device (Google's device-bound sessions, banks) and will still ask you to sign in."));
    let pick = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::new(NSPoint::new(0., 0.), NSSize::new(260., 26.)), false);
    for (dir, name) in &profiles {
        pick.addItemWithTitle(&ns(&format!("{name} ({dir})")));
    }
    a.setAccessoryView(Some(&pick));
    a.addButtonWithTitle(&ns("Import"));
    a.addButtonWithTitle(&ns("Cancel"));
    if a.runModal() != NSAlertFirstButtonReturn {
        return None;
    }
    profiles.get(pick.indexOfSelectedItem().max(0) as usize).map(|p| p.0.clone())
}
