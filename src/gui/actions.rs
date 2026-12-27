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

    /// A newer Gnomac changed setup and the running machine was set up by an older one: ask once per launch and
    /// machine, then run only the changed steps, and reopen the desktop if one of them needs it.
    pub(super) fn offer_setup_upgrade(&self) {
        let c = cfg();
        let Some(st) = current(&c) else { return };
        let Some(r) = older_setup(&c, &st) else { return };
        UPGRADE_ASKED.lock().unwrap().push(st.about.clone());
        self.show();
        let a = NSAlert::new(self.mtm());
        a.setMessageText(&ns(&format!("Update the {} machine for this version of Gnomac?", c.desktop.name())));
        a.setInformativeText(&ns(&format!(
            "This version of Gnomac changes how the machine \"{}\" is set up ({} of {} setup steps are current). \
             Updating runs only the changed steps, usually in seconds. If the desktop is open, it may then restart: save your \
             work in open apps first.\n\nLater: Gnomac asks again next time, or use Repair in Settings → Machine.",
            st.about, r.done, r.total
        )));
        a.addButtonWithTitle(&ns("Update Now"));
        a.addButtonWithTitle(&ns("Later"));
        if a.runModal() != NSAlertFirstButtonReturn {
            log("setup upgrade: later");
            return;
        }
        work("Updating the machine's setup", move || {
            let o = orb::require()?;
            let (reopen, note) = set_up(&o, &c)?;
            if reopen && app::find_window(&o, &c)?.is_some() {
                app::close_window(&o, &c)?;
                app::open_window(&o, &c)?;
            }
            Ok(if note.is_empty() { "Setup complete.".into() } else { note })
        });
    }

    pub(super) fn handle(&self, tag: isize) {
        let mtm = self.mtm();
        let c = cfg();
        let st = current(&c).unwrap_or_default();
        let m = c.machine().to_string();
        let name = c.desktop.name();
        // an action that needs OrbStack, on the machine selected now
        let with_orb = |what: &str, f: Action| {
            if let Some(o) = st.orb() {
                let c = c.clone();
                work(what, move || f(&o, &c));
            }
        };
        let said = |t: &'static str| move |_| t.to_string();
        match tag {
            act::LAUNCH => match &st.orb {
                None => {}
                Some(Detect::Ready { .. }) => work(&format!("Opening {name}"), launch),
                Some(_) => app::open([orb::DOWNLOAD_URL]),
            },
            act::REPAIR => work("Checking the setup", repair),
            act::UPDATE => with_orb("Updating the system", Box::new(update_system)),
            act::CHROME_IMPORT | act::SSH_IMPORT | act::GH_IMPORT | act::T3_IMPORT => {
                if let (Some(o), Some((what, f))) = (st.orb(), import(mtm, tag)) {
                    work_in(tag, what, move || f(&o, &c));
                }
            }
            act::FULLSCREEN if !ax::trusted() => ask_accessibility(mtm, name),
            act::FULLSCREEN => with_orb("Switching full screen", Box::new(|o, c| app::toggle_fullscreen(o, c).map(|_| String::new()))),
            act::CLOSE => with_orb(&format!("Closing {name}"), Box::new(|o, c| app::close_window(o, c).map(|_| format!("{} closed.", c.desktop.name())))),
            act::START_STOP if st.running() => {
                with_orb("Stopping the machine", Box::new(move |o, c| app::stop_machine(o, c.machine()).map(said("Machine stopped."))))
            }
            act::START_STOP => with_orb("Starting the machine", Box::new(move |o, c| o.run(&["start", c.machine()]).map(|_| "Machine started.".into()))),
            act::DELETE => {
                let text =
                    format!("Everything inside '{m}' is lost: installed apps, settings and the Linux home, and its snapshots. Your Mac files are not touched.");
                if confirm(mtm, &format!("Delete the machine '{m}'?"), &text, "Delete") {
                    with_orb("Deleting the machine", Box::new(move |o, c| app::delete(o, c.machine()).map(said("Machine deleted."))));
                }
            }
            act::FINDER => app::open([orb::mac_dir_of(&m)]),
            act::DOWNLOAD => app::open([app::RELEASES]),
            act::LOG => app::open([std::ffi::OsStr::new("-a"), "Console".as_ref(), app::log_path().as_os_str()]),
            act::SNAPSHOT => with_orb("Taking a snapshot", Box::new(|o, c| o.run(&["snapshot", "create", c.machine()]).map(|_| "Snapshot taken.".into()))),
            act::RESTORE => {
                // the menu lists the snapshots newest first (see draw_menus); by index, not by parsing its title
                let i = self.ivars().borrow().snapshots.as_ref().map(|p| p.indexOfSelectedItem()).unwrap_or(-1);
                let Some(snap) = usize::try_from(i).ok().and_then(|i| st.snapshots.iter().flatten().rev().nth(i)).map(|s| s.name.clone()) else { return };
                let text = format!(
                    "The machine stops, and everything in it is replaced by '{snap}'. Changes since then are lost (take a snapshot first to keep them)."
                );
                if confirm(mtm, &format!("Restore '{m}' from '{snap}'?"), &text, "Restore") {
                    with_orb(
                        "Restoring the snapshot",
                        Box::new(move |o, c| app::restore(o, c.machine(), &snap).map(said("Restored. Launch the desktop to start it."))),
                    );
                }
            }
            act::EXPORT => with_orb(
                "Exporting a full backup (the machine pauses meanwhile)",
                Box::new(|o, c| {
                    let f = app::export(o, c.machine())?;
                    app::open([app::backup_dir()]);
                    Ok(format!("Backup written: {}", f.display()))
                }),
            ),
            act::PASSKEY => {
                let on = c.passkey;
                with_orb(
                    if on { "Turning phone passkeys off" } else { "Turning phone passkeys on" },
                    Box::new(move |o, c| {
                        app::set_bridge(o, c, Kind::Passkey, !on)?;
                        Ok(match (on, crate::bridge::chrome_runs(o, c.machine())) {
                            (true, _) => "Phone passkeys are off.".into(),
                            (_, true) => "⚠️ Chrome is open in Linux: quit it there and open it again, it looks for Bluetooth only when it starts.".into(),
                            _ => "Phone passkeys are on. macOS asks once whether Gnomac may use Bluetooth.".into(),
                        })
                    }),
                )
            }
            act::CAMERA | act::MIC => {
                let (k, on) = if tag == act::CAMERA { (Kind::Camera, c.camera) } else { (Kind::Mic, c.mic) };
                with_orb(
                    if on { "Turning the bridge off" } else { "Turning the bridge on" },
                    Box::new(move |o, c| {
                        app::set_bridge(o, c, k, !on)?;
                        Ok(if on { "Bridge off.".into() } else { "Bridge on. macOS asks once for camera/microphone permission for Gnomac.".into() })
                    }),
                )
            }
            act::DESKTOP => self.choose_desktop(),
            act::LOGIN => {
                if let Err(e) = app::set_login_item(!st.login_item) {
                    shared(|s| s.message = format!("⚠️ {e}"));
                }
                REFRESH.store(true, Ordering::SeqCst);
            }
            act::RESOURCES => self.configure_resources(st.resources.unwrap_or_default(), st.running()),
            act::SHOW_WINDOW => self.show(),
            act::INSTALL => {
                let v = View::now(c, st);
                if v.before_setup() {
                    self.show_page(0); // setup installs them, and Home shows how it goes
                    self.handle(act::LAUNCH);
                } else {
                    change_apps(mtm, &v);
                }
            }
            act::UNDO => shared(|s| {
                s.marks.clear();
                s.apps.clear();
                if s.row == act::INSTALL {
                    s.message.clear();
                }
            }),
            t => {
                if let Some(p) = usize::try_from(t - act::EXTRA).ok().and_then(|i| EXTRAS.get(i)) {
                    toggle_extra(p.0, View::now(c, st));
                } else if let Some(p) = usize::try_from(t - act::PREF).ok().and_then(|i| app::PREFS.get(i)) {
                    toggle_pref(p, st.running());
                }
            }
        }
        self.redraw();
    }

    /// Click a box or button as a person does: one that is off or hidden does nothing.
    pub(super) fn click(&self, tag: isize) {
        let ui = self.ivars().borrow();
        let b = ui
            .boxes
            .iter()
            .map(|b| (b.0, &b.1))
            .chain(ui.buttons.iter().map(|b| (b.0, &b.1)))
            .find(|(k, b)| *k == tag && b.isEnabled() && !b.isHidden())
            .map(|b| b.1.clone());
        drop(ui); // the click borrows it
        match b {
            Some(b) => unsafe { b.performClick(None) },
            None => println!("{tag}: off"),
        }
    }

    /// The Apps page as text.
    pub(super) fn say(&self) {
        let ui = self.ivars().borrow();
        let text = |k| ui.labels.iter().find(|l| l.0 == k).map(|l| l.1.stringValue().to_string()).unwrap_or_default();
        let b = &ui.buttons.iter().find(|b| b.0 == act::INSTALL).expect("the button").1;
        println!("[{}]{} {}", b.title(), if b.isEnabled() { "" } else { " off" }, text(lbl::APPS));
        for (k, b, l) in &ui.boxes {
            let s = b.state();
            let mark = if s == NSControlStateValueOn {
                "x"
            } else if s == NSControlStateValueMixed {
                "-"
            } else {
                " "
            };
            println!("[{mark}] {}: {} | {}", extra(*k).map_or("", |e| e.0), l.stringValue(), text(*k));
        }
    }

    fn choose_desktop(&self) {
        let i = self.ivars().borrow().desktop.as_ref().map(|p| p.indexOfSelectedItem()).unwrap_or(-1);
        let Some(d) = usize::try_from(i).ok().and_then(|i| provision::DESKTOPS.get(i)).copied() else { return };
        let Some(c) = save(|c| c.set_desktop(d)) else { return };
        shared(|s| {
            s.status = None;
            s.marks.clear(); // another machine, with other apps
            s.apps.clear();
        });
        REFRESH.store(true, Ordering::SeqCst);
        // that desktop may be running since before a preference was changed
        work(&format!("Switching to {}", d.name()), move || {
            if let Some(o) = orb::detect_orb()
                && o.running(c.machine())?
            {
                provision::refuse_other_desktop(&o, c.machine(), d)?;
                return app::apply_prefs(&o, &c, "");
            }
            Ok(String::new())
        });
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
        let m = cfg().machine().to_string();
        work("Saving resources", move || {
            o.set_resources(&m, r)?;
            if running {
                o.run(&["restart", &m])?;
            }
            Ok("Resources saved.".into())
        });
    }

    /// Can someone see the window now? (Behind others or on another Space it still counts as visible to AppKit.)
    /// Coming back, it gets a fresh status.
    pub(super) fn look(&self) -> bool {
        let seen = self.ivars().borrow().window.as_ref().is_some_and(|w| w.occlusionState().contains(NSWindowOcclusionState::Visible));
        if seen && !VISIBLE.swap(seen, Ordering::SeqCst) {
            REFRESH.store(true, Ordering::SeqCst);
        }
        VISIBLE.store(seen, Ordering::SeqCst);
        seen
    }

    pub(super) fn redraw(&self) {
        let c = cfg();
        let st = current(&c).unwrap_or_default();
        self.draw(c, st);
    }

    pub(super) fn draw(&self, c: Config, st: Status) {
        let v = View::now(c, st);
        let ui = self.ivars().borrow();
        if VISIBLE.load(Ordering::SeqCst) {
            ui.draw_labels(&v);
            ui.draw_controls(&v);
        }
        ui.draw_menus(&v);
    }
}

/// The setup of the running machine, if an older Gnomac did it and nobody was asked yet.
pub(super) fn older_setup<'a>(c: &Config, st: &'a Status) -> Option<&'a provision::Recorded> {
    // only after an app update: drift on the same version (a mutter update) shows in the status instead
    let r = st.setup.as_ref().filter(|r| r.installed && !r.complete() && r.other.is_none() && r.by.as_deref() != Some(env!("CARGO_PKG_VERSION")))?;
    let ask = st.about == c.machine() && st.running() && !is_busy() && !st.locked && !UPGRADE_ASKED.lock().unwrap().contains(&st.about);
    ask.then_some(r)
}

/// What a redraw shows.
struct View {
    c: Config,
    st: Status,
    busy: bool,
    update: Option<String>,
    marks: Vec<(&'static str, bool)>,
    apps: Vec<(&'static str, AppState)>,
}

impl View {
    fn now(c: Config, st: Status) -> View {
        shared(|s| View { c, st, busy: s.busy.is_some(), update: s.update.clone(), marks: s.marks.clone(), apps: s.apps.clone() })
    }
    fn ready(&self) -> bool {
        self.st.orb().is_some()
    }
    fn idle(&self) -> bool {
        !self.busy && !self.st.locked
    }
    /// Is this extra on the machine?
    fn has(&self, id: &str) -> bool {
        !self.before_setup() && self.st.setup.as_ref().is_some_and(|r| r.extras.contains(&id))
    }
    /// Can the page say what is in Linux? Not of a stopped machine, nor of one another Gnomac is changing.
    fn known(&self) -> bool {
        self.before_setup() || self.st.setup.is_some()
    }
    /// Shall it be installed (true) or removed (false)? With what must come or go with it.
    fn mark(&self, id: &str) -> Option<bool> {
        self.st.setup.as_ref().filter(|r| r.installed)?;
        let want = !self.has(id);
        self.marks.iter().any(|(m, w)| *w == want && self.has(m) != *w && provision::along_with(m, want).any(|e| e == id)).then_some(want)
    }
    /// Does its box have a tick? Before setup the choice is saved, and setup installs it.
    fn ticked(&self, id: &str) -> bool {
        if !self.c.desktop.on_fedora() {
            return false; // Gnomac's apps are Fedora's
        }
        if self.before_setup() { self.c.extras.iter().any(|e| e == id) } else { self.mark(id).unwrap_or(self.has(id)) }
    }
    /// What a click on the button removes and installs.
    fn plan(&self) -> (Vec<&'static str>, Vec<&'static str>) {
        let ids = |f: &dyn Fn(&str) -> bool| EXTRAS.iter().map(|e| e.0).filter(|id| f(id)).collect();
        if self.before_setup() {
            (vec![], ids(&|id| self.ticked(id)))
        } else {
            (ids(&|id| self.mark(id) == Some(false)), ids(&|id| self.mark(id) == Some(true)))
        }
    }
    /// How the last click goes, or went, for an app that isn't as it shall be.
    fn app(&self, id: &str) -> Option<&AppState> {
        self.apps.iter().find(|a| a.0 == id && self.mark(id).is_some()).map(|a| &a.1)
    }
    /// The word under an app's box, and its color.
    fn status(&self, id: &str) -> (&'static str, Retained<NSColor>) {
        let (quiet, red) = (NSColor::secondaryLabelColor, NSColor::systemRedColor);
        match (self.app(id), self.mark(id)) {
            (Some(AppState::Waiting), _) => ("Waiting…", quiet()),
            (Some(AppState::Working), Some(false)) => ("Removing…", quiet()),
            (Some(AppState::Working), _) => ("Installing…", quiet()),
            (Some(AppState::Failed(_)), _) => ("Failed", red()),
            (None, Some(false)) => ("Will Remove", red()),
            (None, Some(true)) => ("Will Install", NSColor::controlAccentColor()),
            (None, None) if self.has(id) => ("Installed", quiet()),
            (None, None) if self.ticked(id) => ("Will Install", NSColor::controlAccentColor()),
            (None, None) => ("", quiet()),
        }
    }
    /// Why an agent, or its desktop app, could not be installed.
    fn failure(&self, id: &str) -> Option<String> {
        let app = AGENTS.iter().find(|a| a.0 == id).and_then(|a| a.1);
        let why = [Some(id), app].into_iter().flatten().filter_map(|i| match (self.app(i), app) {
            (Some(AppState::Failed(e)), None) => Some(upper(e)),
            (Some(AppState::Failed(e)), _) => Some(format!("{}: {e}", upper(provision::part_of(i).1.unwrap_or_default()))),
            _ => None,
        });
        let why: Vec<_> = why.collect();
        (!why.is_empty()).then(|| format!("⚠️ {}", why.join(" ")))
    }
    /// What the Apps and Import pages are about: a stopped machine can't be asked what it has.
    fn stage(&self) -> text::Stage {
        match &self.st.machine {
            _ if self.before_setup() => text::Stage::BeforeSetup,
            Some(m) if m.running() || self.st.setup.is_some() => text::Stage::Ready,
            _ => text::Stage::Stopped,
        }
    }
    /// No Linux yet: apps are chosen now and installed at setup.
    fn before_setup(&self) -> bool {
        self.st.orb.is_some() && !self.st.unknown() && (self.st.machine.is_none() || self.st.setup.as_ref().is_some_and(|r| !r.installed))
    }
    /// can this button or menu item be used now?
    fn enabled(&self, k: isize) -> bool {
        let (st, act) = (&self.st, self.ready() && self.idle());
        match k {
            act::LOG | act::SHOW_WINDOW => true,
            act::FINDER => st.machine.is_some(),
            act::LAUNCH => self.idle() && st.orb.is_some() && !st.unknown(),
            act::RESTORE => act && st.snapshots.as_ref().is_some_and(|s| !s.is_empty()),
            act::CLOSE | act::FULLSCREEN => act && st.open(),
            act::REPAIR => act && !st.unknown(),
            act::DOWNLOAD => self.update.is_some(),
            act::CHROME_IMPORT => act && self.st.installed() && (self.has("chrome") || !self.c.desktop.on_fedora()), // Omarchy comes with it
            act::T3_IMPORT => act && self.st.installed() && self.has("t3code"),
            act::SSH_IMPORT | act::GH_IMPORT => act && self.st.installed(),
            act::INSTALL => act && self.plan() != (vec![], vec![]) && (self.before_setup() || st.installed()),
            act::UNDO => self.idle(),
            k if k >= act::EXTRA => self.c.desktop.on_fedora() && self.idle() && (self.before_setup() || act && self.st.installed()),
            act::CAMERA | act::MIC | act::PASSKEY => act && st.running() && st.installed(),
            _ => act && st.machine.is_some(),
        }
    }
    /// is this switch or menu item on?
    fn on(&self, k: isize) -> bool {
        match k {
            act::LOGIN => self.st.login_item,
            act::CAMERA => self.c.camera,
            act::MIC => self.c.mic,
            act::PASSKEY => self.c.passkey,
            k if k >= act::PREF => app::PREFS.get((k - act::PREF) as usize).is_some_and(|p| self.c.get(p.key)),
            _ => false,
        }
    }
    fn label(&self, k: isize) -> Option<String> {
        let (st, c) = (&self.st, &self.c);
        let update = self.update.as_deref();
        let (row, message) = shared(|s| (s.row, s.message.clone()));
        if k == text_row(row) && !message.is_empty() {
            return Some(message);
        }
        Some(match k {
            lbl::APPS if !c.desktop.on_fedora() => format!("{} installs apps itself: Install in its menu (⌘ Space in full screen).", c.desktop.name()),
            lbl::APPS if st.locked && !self.known() => "Another setup, install or update of this machine is running.".into(),
            lbl::APPS if st.running() && !self.known() => "Looking at what is in Linux…".into(),
            lbl::APPS => text::apps_hint(c.desktop, self.stage(), self.plan() != (vec![], vec![])),
            lbl::AGENTS => "250 to 500 MB each. Sign in to them in Linux.".into(),
            lbl::IMPORT => text::import_hint(c.desktop, self.stage()),
            act::T3_IMPORT if !c.desktop.on_fedora() => format!("Not in {}.", c.desktop.name()),
            act::CHROME_IMPORT | act::T3_IMPORT if st.installed() && !self.enabled(k) && self.idle() && self.ready() => {
                format!("Needs {} in Linux: install it on the Apps page.", if k == act::T3_IMPORT { "T3 Code" } else { "Google Chrome" })
            }
            act::CHROME_IMPORT => "Sign-ins to most sites, saved passwords, bookmarks and history. Not Google accounts.".into(),
            act::T3_IMPORT => "Labs, threads, composer, sidebar and fonts, from the T3 web app.".into(),
            act::SSH_IMPORT => "The Mac's own ~/.ssh, linked: always the same in both.".into(),
            act::GH_IMPORT => "The GitHub CLI (gh) in Linux, signed in as you are on the Mac.".into(),
            k if k >= lbl::DONE => return None,
            k if k >= act::EXTRA => {
                let id = EXTRAS[(k - act::EXTRA) as usize].0;
                self.failure(id).unwrap_or_else(|| text::app_text(id).into())
            }
            lbl::STATUS => {
                let message = shared(|s| s.message.clone());
                if !message.is_empty() && (self.busy || message.starts_with('⚠')) { message } else { text::status_text(st, c.desktop) }
            }
            lbl::DETAIL => text::detail_text(st, c.desktop, update),
            lbl::KEYBOARD => text::keyboard_text(st.mac_layout.as_deref(), c.keyboard_match),
            lbl::CMD => keys::tap::status(c),
            lbl::DARK if c.desktop == provision::Desktop::Omarchy => "Omarchy has themes instead: Appearance, in its menu.".into(),
            lbl::DARK => "The desktop and its apps use the dark style.".into(),
            lbl::CAMERA => text::bridge_text(Kind::Camera, c.camera, crate::bridge::last_state(Kind::Camera)),
            lbl::MIC => text::bridge_text(Kind::Mic, c.mic, crate::bridge::last_state(Kind::Mic)),
            lbl::PASSKEY => text::bridge_text(Kind::Passkey, c.passkey, crate::bridge::last_state(Kind::Passkey)),
            lbl::LAN => text::lan_text(crate::bridge::lan_denied()),
            lbl::CLIPBOARD => crate::clip::status(c, st.open()),
            lbl::MACHINE => text::machine_text(st, c.machine()),
            lbl::SNAPSHOTS => text::snapshots_text(st),
            lbl::SETUP => text::setup_text(st),
            lbl::HOST => format!("{}.orb.local: Linux services are reachable from the Mac by this name", c.machine()),
            lbl::IP => match &st.machine {
                Some(m) if m.ip4.is_empty() => "No address (machine stopped)".into(),
                Some(m) => format!("IPv4 {}", m.ip4),
                None => String::new(),
            },
            lbl::RESOURCES => text::resources_text(st.resources),
            lbl::LINUX_FILES => format!("~/OrbStack/{} on the Mac", c.machine()),
            lbl::NEW_VERSION => text::version_text(update, c.update_check),
            _ => return None,
        })
    }
}

fn state(on: bool) -> NSControlStateValue {
    if on { NSControlStateValueOn } else { NSControlStateValueOff }
}

impl Ui {
    fn draw_labels(&self, v: &View) {
        // the page has room for one long reason; all of each is in the tooltip
        let lines = if v.apps.iter().filter(|a| matches!(a.1, AppState::Failed(_))).count() > 1 { 1 } else { 2 };
        for (k, l) in &self.labels {
            if extra(*k).is_some() {
                l.setMaximumNumberOfLines(lines);
            }
            if let Some(t) = v.label(*k).filter(|t| l.stringValue().to_string() != *t) {
                l.setStringValue(&ns(&t));
                l.setToolTip(t.starts_with('⚠').then(|| ns(&t)).as_deref());
            }
        }
    }

    fn draw_controls(&self, v: &View) {
        let name = v.c.desktop.name();
        if let Some(b) = &self.launch {
            let (title, icon) = text::launch_button(&v.st);
            b.setTitle(&ns(&if title == "Get OrbStack" { title.into() } else { format!("{title} {name}") }));
            if self.launch_icon.replace(icon) != icon {
                b.setImage(symbol(icon, 14.0).as_deref());
            }
            b.setEnabled(v.enabled(act::LAUNCH));
        }
        if let Some(bar) = &self.bar {
            let progress = shared(|s| s.progress);
            bar.setHidden(progress.is_none());
            bar.setDoubleValue(progress.unwrap_or(0.0) * 100.0);
        }
        let row = shared(|s| if s.busy.is_some() { s.row } else { 0 });
        for (k, s) in &self.spinners {
            let on = *k == row || extra(*k).is_some_and(|e| v.app(e.0) == Some(&AppState::Working));
            if s.isHidden() == on {
                s.setHidden(!on);
                unsafe { if on { s.startAnimation(None) } else { s.stopAnimation(None) } };
            }
        }
        for (k, b) in self.buttons.iter().filter(|(k, _)| self.spinners.iter().any(|s| s.0 == *k)) {
            b.setHidden(*k == row);
        }
        for (k, b, l) in &self.boxes {
            let Some((id, _)) = extra(*k) else { continue };
            b.setAllowsMixedState(!v.known()); // a dash: nobody knows
            b.setState(if v.known() { state(v.ticked(id)) } else { NSControlStateValueMixed });
            b.setEnabled(v.enabled(*k));
            let (text, color) = v.status(id);
            l.setStringValue(&ns(text));
            l.setTextColor(Some(&color));
        }
        for (k, sw) in &self.switches {
            sw.setState(state(v.on(*k)));
            sw.setEnabled(match *k {
                act::LOGIN => true,
                act::CAMERA | act::MIC | act::PASSKEY => v.enabled(*k),
                k if k == pref("launch_on_open") || k == pref("update_check") => true,
                k if k == pref("dark") && v.c.desktop == provision::Desktop::Omarchy => false,
                _ => v.idle() && v.ready(),
            });
        }
        for (k, b) in &self.buttons {
            match *k {
                act::START_STOP => b.setTitle(&ns(if v.st.running() { "Stop" } else { "Start" })),
                act::CLOSE => b.setTitle(&ns(&format!("Close {name}"))),
                act::INSTALL => {
                    let (remove, install) = v.plan();
                    b.setTitle(&ns(&text::change_button(install.len(), remove.len(), v.stage())));
                }
                act::UNDO => b.setHidden(v.before_setup() || v.plan() == (vec![], vec![])),
                _ => {}
            }
            b.setEnabled(v.enabled(*k));
        }
    }

    fn draw_menus(&self, v: &View) {
        let name = v.c.desktop.name();
        for (k, it) in &self.menu {
            match *k {
                act::LAUNCH => it.setTitle(&ns(&format!("Launch {name}"))),
                act::CLOSE => it.setTitle(&ns(&format!("Close {name}"))),
                _ => {}
            }
            it.setEnabled(v.enabled(*k));
            it.setState(state(v.on(*k)));
        }
        if let Some(p) = &self.desktop {
            p.selectItemAtIndex(v.c.desktop as isize);
            p.setEnabled(v.idle());
        }
        if let Some(p) = &self.snapshots {
            let mut names: Vec<String> = v.st.snapshots.iter().flatten().rev().map(|s| format!("{}  ({})", s.name, s.created)).collect();
            p.setEnabled(!names.is_empty());
            if names.is_empty() {
                names.push("No snapshots".into());
            }
            let cur: Vec<String> = (0..p.numberOfItems()).map(|i| p.itemTitleAtIndex(i).to_string()).collect();
            if cur != names {
                p.removeAllItems();
                names.iter().for_each(|n| p.addItemWithTitle(&ns(n)));
            }
        }
    }
}

/// Change the settings; a failure is shown. Returns the settings now in force.
fn save(change: impl FnOnce(&mut Config)) -> Option<Config> {
    Config::update(change).map_err(|e| shared(|s| s.message = format!("⚠️ {e}"))).ok()
}

fn toggle_pref(p: &'static app::Pref, running: bool) {
    let Some(c) = save(|c| *(p.field)(c) ^= true) else { return };
    if p.key == "cmd_capture" && c.cmd_capture && !ax::trusted() {
        ax::ask_permission();
    }
    if p.in_guest && running {
        work("Applying", move || app::apply_prefs(&orb::require()?, &c, p.key));
    }
    REFRESH.store(true, Ordering::SeqCst);
}

/// The app a tag stands for.
fn extra(tag: isize) -> Option<&'static (&'static str, &'static str)> {
    usize::try_from(tag - act::EXTRA).ok().and_then(|i| EXTRAS.get(i))
}

/// The text that says how the work of this button goes: a desktop app's button is in its agent's row.
fn text_row(k: isize) -> isize {
    if k == act::INSTALL {
        return lbl::APPS;
    }
    let agent = extra(k).and_then(|(id, _)| AGENTS.iter().find(|(_, app)| *app == Some(id)));
    agent.and_then(|a| EXTRAS.iter().position(|e| e.0 == a.0)).map_or(k, |i| act::EXTRA + i as isize)
}

/// A click on an app's box: mark it, and what must come or go with it, for the change or, if it is so already, not.
fn toggle_extra(id: &'static str, v: View) {
    let want = !v.ticked(id);
    if v.before_setup() {
        save(|c| c.choose_extra(id, want));
        return;
    }
    shared(|s| {
        if s.busy.is_none() && s.row == act::INSTALL {
            s.message.clear(); // how the last click went
        }
        for e in provision::along_with(id, want) {
            s.apps.retain(|a| a.0 != e);
            s.marks.retain(|m| m.0 != e);
            if v.has(e) != want {
                s.marks.push((e, want));
            }
        }
    });
}

fn upper(s: &str) -> String {
    s.chars().take(1).flat_map(char::to_uppercase).chain(s.chars().skip(1)).collect()
}

/// What is about to go, a line for each part, and what stays of an agent that loses only one.
fn removal(v: &View, remove: &[&'static str]) -> String {
    let line = |id: &&str| match provision::part_of(id) {
        (name, Some(part)) => format!("{name}: {part}"),
        (name, None) => name.into(),
    };
    let stays = AGENTS.iter().filter_map(|(id, app)| {
        let (goes, app) = (|i: &str| remove.contains(&i), (*app)?);
        let name = provision::part_of(id).0;
        match (goes(id), goes(app)) {
            (true, false) if v.ticked(app) => Some(format!("The {name} desktop app stays.")),
            (false, true) if v.ticked(id) => Some(format!("{name} stays in the terminal.")),
            _ => None,
        }
    });
    let stays: Vec<_> = stays.chain(["Settings and sign-ins stay in Linux.".into()]).collect();
    format!("{}\n\n{}", remove.iter().map(line).collect::<Vec<_>>().join("\n"), stays.join("\n"))
}

/// Remove and install what is marked, one after another. What fails stays marked.
fn change_apps(mtm: MainThreadMarker, v: &View) {
    let (remove, install) = v.plan();
    let ok = text::change_button(install.len(), remove.len(), v.stage());
    if !remove.is_empty() && !confirm(mtm, "Remove from Linux?", &removal(v, &remove), &ok) {
        return;
    }
    let n = remove.len() + install.len();
    work_in(act::INSTALL, "Changing the apps in Linux", move || {
        shared(|s| s.apps = remove.iter().chain(&install).map(|id| (*id, AppState::Waiting)).collect());
        let mut i = 0;
        let mut goes = false; // the app at hand is being removed
        let all = orb::require().and_then(|o| {
            app::set_extras(&o, &remove, &install, &mut |ev| match ev {
                provision::Event::Line(l) => log(l),
                provision::Event::App(id, None) => {
                    i += 1;
                    goes = remove.contains(&id);
                    shared(|s| {
                        let what = if goes { "Removing" } else { "Installing" };
                        s.message = format!("{what} {}, {} of {n}…", provision::name_of(id), i.min(n));
                        s.progress = Some((i.min(n) - 1) as f64 / n as f64);
                        app_state(s, id, AppState::Working);
                    })
                }
                provision::Event::App(id, Some(Ok(()))) => changed(id, !goes),
                provision::Event::App(id, Some(Err(e))) => shared(|s| app_state(s, id, AppState::Failed(e.clone()))),
                _ => {}
            })
        });
        shared(|s| s.apps.retain(|a| matches!(a.1, AppState::Failed(_))));
        let (gone, new) = all?;
        let text = provision::summary(&gone, &new);
        if gone.iter().chain(&new).any(|a| a.1.is_err()) { Err(text) } else { Ok(text) }
    });
}

fn app_state(s: &mut Shared, id: &'static str, state: AppState) {
    s.apps.retain(|a| a.0 != id);
    s.apps.push((id, state));
}

/// Shown now, not at the next look into the machine.
fn changed(id: &'static str, installed: bool) {
    shared(|s| {
        s.apps.retain(|a| a.0 != id);
        if let Some(r) = s.status.as_mut().and_then(|st| st.setup.as_mut()) {
            r.extras.retain(|e| *e != id);
            r.extras.extend(installed.then_some(id));
        }
        s.settle();
    });
}

fn update_system(o: &orb::Orb, c: &Config) -> Result<String, String> {
    app::update(o, c, &mut |ev| match ev {
        provision::Event::Step { index, total, title, .. } => {
            shared(|s| s.message = format!("Updating, then checking setup {} of {total}: {title}", index + 1))
        }
        provision::Event::Line(l) => {
            log(l);
            shared(|s| s.message = format!("Updating: {}", l.chars().take(80).collect::<String>()));
        }
        provision::Event::App(..) => {}
    })
}

/// Real macOS full screen needs Accessibility; without it, say how to allow it.
fn ask_accessibility(mtm: MainThreadMarker, desktop: &str) {
    if confirm(
        mtm,
        &format!("Make {desktop} full screen from the Mac"),
        "OrbStack's window has no full screen command of its own, so Gnomac switches it through Accessibility. \
         Turn Gnomac on in System Settings → Privacy & Security → Accessibility, then try again (already on there? Remove it with −, then add it again). Immersive Mode \
         then also opens the desktop in full screen.",
        "Allow Accessibility…",
    ) {
        ax::ask_permission();
    }
}

/// Work on the selected machine; returns what to tell the user.
type Action = Box<dyn FnOnce(&orb::Orb, &Config) -> Result<String, String> + Send>;
type Import = (&'static str, Action);

/// One of the Apps page's imports, after asking what must be asked. None: cancelled, or not possible (the user was told).
fn import(mtm: MainThreadMarker, tag: isize) -> Option<Import> {
    Some(match tag {
        act::CHROME_IMPORT => {
            let p = chrome_profile_picker(mtm)?;
            (
                "Importing from Mac Chrome",
                Box::new(move |o, c| crate::chrome::import(o, c.machine(), &p).map(|s| format!("Imported {s}. {}", crate::chrome::GOOGLE_NOTE))),
            )
        }
        act::SSH_IMPORT => ("Linking SSH keys", Box::new(|o, c| crate::dotfiles::ssh(o, c.machine()).map(|s| format!("Imported {s}.")))),
        act::GH_IMPORT => {
            confirm(
                mtm,
                "Import GitHub CLI",
                "Installs gh in Linux, copies your gh settings, and signs it in to github.com \
                 with your Mac's gh login. macOS asks whether Gnomac may read that login from your Keychain: allow it. In Linux the \
                 login is kept by gh (in the keyring, or its config file).",
                "Import",
            )
            .then_some(())?;
            ("Importing GitHub CLI", Box::new(|o, c| crate::dotfiles::gh(o, c.machine()).map(|s| format!("Imported {s}."))))
        }
        _ => {
            if crate::chrome::profiles().is_err_and(|e| e == crate::chrome::BLOCKED) {
                guide_full_disk_access(mtm, act::T3_IMPORT);
                return None;
            }
            confirm(
                mtm,
                "Import from Mac T3",
                "Copies your T3 web app preferences (app.t3.codes in Mac Chrome): labs, threads, composer, \
                 sidebar, fonts and more, into T3 Code in Linux. Quit T3 Code in Linux first, and have the desktop open: T3 Code opens there for a moment. The old settings stay as \
                 client-settings.json.before-import.\n\nModels and providers live on the T3 server you connect to and come with it.",
                "Import",
            )
            .then_some(())?;
            ("Importing T3 settings", Box::new(|o, c| crate::t3::import(o, c.machine()).map(|s| format!("Imported {s}. Open T3 Code in Linux."))))
        }
    })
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
    a.setInformativeText(&ns("Copies the profile's cookies (your sign-ins to most sites), saved passwords, bookmarks and history into Chrome \
        in Linux, replacing what is there (kept as \"…before-import\" files). Quit Chrome in Linux first; Mac Chrome can stay open.\n\n\
        macOS asks whether Gnomac may use Chrome's key from your Keychain: allow it. In Linux, the imported passwords and \
        cookies are protected only by the machine's file permissions (Linux Chrome's built-in key), not by a keyring.\n\n\
        Google accounts are not copied: Google signs you out everywhere when one sign-in is used on two systems. Sign in once in Linux; \
        signing in to Chrome there also brings synced passwords and bookmarks. Most other sites stay signed in; some, like banks, ask again."));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_on_the_apps_page() {
        // the marks are the app's own state: one test for all of it
        let view = |extras: &[&'static str]| {
            let setup = provision::Recorded { installed: true, extras: extras.to_vec(), ..Default::default() };
            shared(|s| {
                s.status = Some(Status { setup: Some(setup), ..Default::default() });
                s.settle();
            });
            View::now(Config::default(), shared(|s| s.status.clone()).unwrap())
        };
        let click = |id, extras: &[&'static str]| {
            toggle_extra(id, view(extras));
            view(extras).plan()
        };
        let button = |v: &View| text::change_button(v.plan().1.len(), v.plan().0.len(), v.stage());
        let there = ["chrome", "whatsapp", "omp"];
        let mut v = view(&there);
        v.c.extras = vec!["codex".into()]; // the choice for a new machine is not one for this
        assert_eq!((button(&v).as_str(), v.ticked("omp"), v.ticked("codex")), ("Install", true, false));
        // Chrome takes WhatsApp along, and a second click on Chrome only keeps Chrome
        assert_eq!(click("chrome", &there), (vec!["chrome", "whatsapp"], vec![]));
        assert_eq!(click("chrome", &there), (vec!["whatsapp"], vec![]));
        assert_eq!(click("whatsapp", &there), (vec![], vec![]));
        // WhatsApp brings Chrome
        assert_eq!(click("whatsapp", &["omp"]), (vec![], vec!["chrome", "whatsapp"]));
        assert_eq!(click("omp", &["omp"]), (vec!["omp"], vec!["chrome", "whatsapp"]));
        assert_eq!(button(&view(&["omp"])), "Install 2, Remove 1");
        // each part of an agent by itself, and the question names what goes and what stays
        let both = ["opencode", "codex", "opencodeapp", "codexapp"];
        view(&both);
        shared(|s| s.marks.clear());
        assert_eq!(click("opencodeapp", &both), (vec!["opencodeapp"], vec![]));
        let text = removal(&view(&both), &["opencodeapp"]);
        assert_eq!(text, "OpenCode: desktop app\n\nOpenCode stays in the terminal.\nSettings and sign-ins stay in Linux.");
        assert_eq!(click("codex", &both), (vec!["codex", "opencodeapp"], vec![]));
        let text = removal(&view(&both), &["codex", "opencodeapp"]);
        assert!(text.starts_with("Codex: terminal command\nOpenCode: desktop app\n\nThe Codex desktop app stays.\nOpenCode stays"), "{text}");
        click("opencode", &both);
        assert!(!removal(&view(&both), &view(&both).plan().0).contains("OpenCode stays"), "all of it goes");
        shared(|s| s.marks = vec![("chrome", true), ("whatsapp", true), ("omp", false)]);
        // done inside Linux meanwhile: no longer marked, and not again when that is undone there
        assert_eq!(view(&["chrome"]).plan(), (vec![], vec!["whatsapp"]));
        assert_eq!(view(&["chrome", "whatsapp", "omp"]).plan(), (vec![], vec![]));
        assert_eq!(view(&["omp"]).plan(), (vec![], vec![]));
        // a mark on Chrome names a WhatsApp installed meanwhile too
        assert_eq!(click("chrome", &["chrome"]), (vec!["chrome"], vec![]));
        assert_eq!(view(&["chrome", "whatsapp"]).plan(), (vec!["chrome", "whatsapp"], vec![]));
        view(&[]);
        // a desktop app's failure shows in its agent's row, until it is there
        click("codexapp", &[]);
        shared(|s| s.apps = vec![("codexapp", AppState::Failed("no network".into()))]);
        let v = view(&[]);
        assert_eq!((v.failure("codex").as_deref(), v.status("codexapp").0), (Some("⚠️ Desktop app: no network"), "Failed"));
        let v = view(&["codexapp"]);
        assert_eq!((v.failure("codex"), v.status("codexapp").0), (None, "Installed"));
    }
}
