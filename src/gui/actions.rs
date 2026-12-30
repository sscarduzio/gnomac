//! What the window's controls do, and its periodic redraw.
use super::*;

impl Controller {
    pub(super) fn mtm(&self) -> MainThreadMarker {
        MainThreadMarker::from(self)
    }

    pub(super) fn show(&self) {
        if ANSWER.lock().unwrap().is_some() {
            return; // a picture is drawn (`pages::picture`): no window
        }
        if let Some(w) = &self.ivars().borrow().window {
            if w.isMiniaturized() {
                w.deminiaturize(None);
            }
            w.makeKeyAndOrderFront(None);
        }
        self.dock();
        if !app::background() {
            NSApplication::sharedApplication(self.mtm()).activate();
            // macOS lets us only if the program in front agrees: a Linux window of ours does when told
            if let Some(m) = app::in_front(&vm::files(), &all()) {
                let _ = vm::files().tell(&m, &format!("front {}", std::process::id()));
            }
        }
    }

    /// In the Dock and in Cmd-Tab, or only in the menu bar.
    fn dock(&self) {
        let ns_app = NSApplication::sharedApplication(self.mtm());
        // a hidden app's window counts as not visible
        let open = ns_app.isHidden() || self.ivars().borrow().window.as_ref().is_some_and(|w| w.isVisible() || w.isMiniaturized());
        let want =
            if in_dock(open, all().iter().any(Machine::running)) { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory };
        if ns_app.activationPolicy() != want {
            ns_app.setActivationPolicy(want);
        }
    }

    /// See which machines there are and which run.
    pub(super) fn follow(&self) {
        let found = vm::files().machines();
        let now = found.clone().unwrap_or_default();
        let ran = all();
        let runs = |all: &[Machine], m: &str| all.iter().any(|x| x.name == m && x.running());
        for m in now.iter().filter(|m| m.running() && !runs(&ran, &m.name)) {
            side(&m.name, |s| {
                if s.busy.is_none() {
                    s.message.clear(); // how the last one ended
                }
            });
        }
        if now.iter().map(|m| (&m.name, m.running())).ne(ran.iter().map(|m| (&m.name, m.running()))) {
            REFRESH.store(true, Ordering::SeqCst);
        }
        let up = now.iter().any(Machine::running);
        // links and the menu are about the Linux the user looks at
        if let Some(m) = up.then(|| app::in_front(&vm::files(), &now)).flatten() {
            app::select(&m);
        }
        let ok = found.is_ok();
        shared(|s| s.all = Some(found));
        self.dock();
        let at = shared(|s| s.at.clone());
        if ok && at.is_some_and(|m| !now.iter().any(|x| x.name == m)) {
            self.show_page(MACHINES); // the machine is gone
        }
    }

    /// Into a machine.
    pub(super) fn enter(&self, machine: &str, page: usize) {
        shared(|s| s.at = Some(machine.into()));
        REFRESH.store(true, Ordering::SeqCst);
        self.show_page(page);
        self.redraw();
    }

    /// A gnomac:// address, or a word from Linux, about this machine.
    pub(super) fn go(&self, what: &str, page: &str, machine: &str) {
        log(&format!("url: {what} ({machine})"));
        let there = all().iter().any(|m| m.name == machine);
        match what {
            "machines" => {
                self.show();
                self.show_page(MACHINES);
            }
            "settings" => {
                self.show();
                // what they were called up to 0.3
                let page = match &*page.to_lowercase() {
                    "startup" => "general",
                    "machine" => "system",
                    p => p,
                }
                .to_string();
                match PAGES.iter().position(|p| p.0.eq_ignore_ascii_case(&page)).unwrap_or(0) {
                    i if i >= MACHINES => self.show_page(i),
                    i if there => self.enter(machine, i),
                    _ => self.show_page(MACHINES),
                }
            }
            "fullscreen" if there => self.handle_for(machine, act::FULLSCREEN),
            "update" if there => {
                self.show();
                self.enter(machine, 0);
                self.handle(act::UPDATE);
            }
            _ => {}
        }
    }

    /// The pages of the outer level leave the machine.
    pub(super) fn show_page(&self, i: usize) {
        if i >= MACHINES {
            shared(|s| s.at = None);
        }
        let mut ui = self.ivars().borrow_mut();
        ui.levels.iter().enumerate().for_each(|(n, l)| l.setHidden((n == 0) != (i < MACHINES)));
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
        let Some((c, r)) = older_setup() else { return };
        UPGRADE_ASKED.lock().unwrap().push(c.machine.clone());
        self.show();
        let a = NSAlert::new(self.mtm());
        a.setMessageText(&ns(&format!("Update {} for this version of Gnomac?", c.name)));
        a.setInformativeText(&ns(&format!(
            "This version of Gnomac changes how \"{}\" is set up ({} of {} setup steps are current). \
             Updating runs only the changed steps, usually in seconds. Some changes are only used after Linux restarts.\n\nLater: Gnomac asks again next time, or use Repair on its System page.",
            c.name, r.done, r.total
        )));
        a.addButtonWithTitle(&ns("Update Now"));
        a.addButtonWithTitle(&ns("Later"));
        if !ask(&a) {
            log("setup upgrade: later");
            return;
        }
        self.enter(&c.machine, 0);
        work(&c.machine.clone(), "Updating the machine's setup", move || {
            let o = vm::require()?;
            let (reopen, note) = set_up(&o, &c)?;
            let done = if reopen { "Setup complete. Restart Linux to use what changed." } else { "Setup complete." };
            Ok(if note.is_empty() { done.into() } else { note })
        });
    }

    /// A control in the window: about the machine whose pages these are, or the one of its row.
    pub(super) fn handle(&self, tag: isize) {
        let row = usize::try_from(tag - act::ROW).ok().and_then(|i| Some((self.ivars().borrow().rows.get(i / 10)?.shows.machine.clone(), act::IN_ROW[i % 10])));
        match row {
            Some((m, tag)) => self.handle_for(&m, tag),
            None => self.handle_for(&cfg().machine, tag),
        }
    }

    pub(super) fn handle_for(&self, m: &str, tag: isize) {
        let mtm = self.mtm();
        let c = Config::of(m);
        let st = status_of(m);
        let m = m.to_string();
        let name = c.name.clone();
        // an action on this machine
        let with_vm = |what: &str, f: Action| {
            if let Ok(o) = vm::require() {
                let c = c.clone();
                work(&m, what, move || f(&o, &c));
            }
        };
        match tag {
            act::NEW => self.new_machine(),
            act::BACK => self.show_page(MACHINES),
            act::ENTER => self.enter(&m, 0),
            act::RENAME => {
                let all = all();
                if let Some(new) =
                    self.ask_name(&format!("Rename \"{name}\""), "Only the name in Gnomac changes, nothing in Linux.", "Rename", &name, None, &|n| {
                        app::check_name(&all, &m, n)
                    })
                    && let Err(e) = app::rename(&m, &new)
                {
                    side(&m, |s| s.message = format!("⚠️ {}", upper(&e)));
                }
                self.follow();
            }
            act::LAUNCH if all().iter().any(|x| x.name == m && x.running() && !x.unfinished) && text::launch_button(&st).0 != "Set Up" => {
                app::select(&m);
                drop(vm::require().map(|o| app::show_window(&o, &m)))
            }
            act::LAUNCH if !self.enough_memory(&m, &name) => {}
            act::LAUNCH => {
                let m2 = m.clone();
                shared(|s| s.note.clear());
                work(&m, &format!("Opening {name}"), move || launch(&m2))
            }
            act::CANCEL => side(&m, |s| {
                s.stop.store(true, Ordering::SeqCst);
                s.message = "Cancelling…".into();
            }),
            act::REPAIR => {
                let m2 = m.clone();
                work(&m, "Checking the setup", move || repair(&m2))
            }
            act::UPDATE => {
                let text = format!("{SHUTS_DOWN} After a snapshot it comes back, and its system and apps are updated.");
                if confirm(mtm, "Update the Linux system?", &text, "Update") {
                    with_vm("Updating the system", Box::new(update_system));
                }
            }
            act::CHROME_IMPORT | act::SSH_IMPORT | act::GH_IMPORT | act::T3_IMPORT => {
                if let (Some(o), Some((what, f))) = (st.vm(), import(mtm, &m, tag)) {
                    work_in(&m, tag, what, move || {
                        // off, maybe only since macOS's dialogs were answered
                        if !o.running(&c.machine)? {
                            app::open_window(&o, &c)?;
                        }
                        f(&o, &c)
                    });
                }
            }
            act::FULLSCREEN => with_vm("Switching full screen", Box::new(|o, c| app::toggle_fullscreen(o, c).map(|_| String::new()))),
            act::CLOSE => with_vm("Shutting Linux down", Box::new(|o, c| app::stop_machine(o, &c.machine).map(|_| String::new()))),
            act::DELETE => {
                let Some(x) = all().into_iter().find(|x| x.name == m) else { return };
                let snapshots = vm::files().snapshots(&m).map_or(0, |s| s.len());
                if confirm_loss(mtm, &format!("Delete \"{name}\"?"), &text::delete_text(&x, snapshots), "Delete") {
                    with_vm("Deleting", Box::new(|o, c| app::delete(o, &c.machine).map(|_| format!("\"{}\" is deleted.", c.name))));
                }
            }
            act::FINDER => {
                let _ = std::fs::create_dir_all(app::shared_dir());
                app::open([app::shared_dir()]);
            }
            act::DOWNLOAD => app::open([app::RELEASES]),
            act::PRIVACY => app::open(["x-apple.systempreferences:com.apple.preference.security?Privacy"]),
            act::LOG => app::open([std::ffi::OsStr::new("-a"), "Console".as_ref(), app::log_path().as_os_str()]),
            act::SNAPSHOT => {
                if !st.running() || confirm(mtm, "Take a snapshot?", &format!("{SHUTS_DOWN} After the snapshot it comes back."), "Take Snapshot") {
                    with_vm("Taking a snapshot", Box::new(|o, c| app::snapshot(o, c, None).map(|_| "Snapshot taken.".into())));
                }
            }
            act::RESTORE => {
                // the menu lists the snapshots newest first (see draw_menus); by index, not by parsing its title
                let i = self.ivars().borrow().snapshots.as_ref().map(|p| p.indexOfSelectedItem()).unwrap_or(-1);
                let Some(snap) = usize::try_from(i).ok().and_then(|i| st.snapshots.iter().flatten().rev().nth(i)).map(|s| s.name.clone()) else { return };
                let text = format!(
                    "Linux shuts down, and everything in it is replaced by '{snap}'. How it is now is kept as a snapshot too, named \"before-restore\"."
                );
                if confirm(mtm, &format!("Restore \"{name}\" from '{snap}'?"), &text, "Restore") {
                    with_vm(
                        "Restoring the snapshot",
                        Box::new(move |o, c| app::restore(o, &c.machine, &snap).map(|kept| format!("Restored. How it was is snapshot {kept}."))),
                    );
                }
            }
            act::PASSKEY => {
                let on = c.passkey;
                with_vm(
                    if on { "Turning phone passkeys off" } else { "Turning phone passkeys on" },
                    Box::new(move |o, c| {
                        app::set_passkey(o, &c.machine, !on)?;
                        Ok(match (on, crate::bridge::chrome_runs(o, &c.machine)) {
                            (true, _) => "Phone passkeys are off.".into(),
                            (_, true) => "⚠️ Chrome is open in Linux: quit it there and open it again, it looks for Bluetooth only when it starts.".into(),
                            _ => "Phone passkeys are on. macOS asks once whether Gnomac may use Bluetooth.".into(),
                        })
                    }),
                )
            }
            act::LOGIN => {
                if let Err(e) = app::set_login_item(!shared(|s| s.login_item)) {
                    shared(|s| s.note = format!("⚠️ {e}"));
                }
                REFRESH.store(true, Ordering::SeqCst);
            }
            act::RESOURCES => self.configure_resources(&m, st.resources.unwrap_or_default(), &text::resources_text(&st, vm::mac()), st.running()),
            act::SHOW_WINDOW => self.show(),
            act::INSTALL => {
                let v = View::now(c, None);
                if v.before_setup() {
                    self.show_page(0); // setup installs them, and Home shows how it goes
                    self.handle(act::LAUNCH);
                } else {
                    change_apps(mtm, &v);
                }
            }
            act::UNDO => side(&m, |s| {
                s.marks.clear();
                s.apps.clear();
                if s.row == act::INSTALL {
                    s.message.clear();
                }
            }),
            t => {
                if let Some(p) = usize::try_from(t - act::EXTRA).ok().and_then(|i| EXTRAS.get(i)) {
                    toggle_extra(p.0, View::now(c, None));
                } else if let Some(p) = usize::try_from(t - act::PREF).ok().and_then(|i| app::PREFS.get(i)) {
                    toggle_pref(&m, p, st.running());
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

    /// The Apps page as text, and how Chrome's import went.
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
        println!("Chrome Profile: {}", text(act::CHROME_IMPORT));
    }

    /// Is there room for one more, or does the user want it anyway?
    fn enough_memory(&self, m: &str, name: &str) -> bool {
        let (o, mac) = (vm::files(), vm::mac());
        let takes = |m: &str| o.resources(m).unwrap_or_default().on(mac).memory_mib;
        let others: Vec<_> = all().into_iter().filter(|x| x.running() && x.name != m).collect();
        let sum = takes(m) + others.iter().map(|x| takes(&x.name)).sum::<u64>();
        let names = others.iter().map(|x| format!("\"{}\"", x.called)).collect::<Vec<_>>().join(" and ");
        others.is_empty()
            || !vm::short_of_memory(sum, mac.1)
            || confirm(self.mtm(), &format!("Open \"{name}\" too?"), &text::memory_text(&names, others.len(), sum, mac.1), "Open Anyway")
    }

    /// The list as text.
    pub(super) fn say_list(&self) {
        self.draw_list();
        for r in &self.ivars().borrow().rows {
            let (s, b) = (&r.shows, r.shows.button);
            println!(
                "{} | {} | {:?} | {} | [{}]{} shut-down={} delete={}",
                s.machine,
                s.name,
                s.dot,
                r.text.stringValue(),
                b.0,
                if b.2 { "" } else { " off" },
                s.can[0],
                s.can[1]
            );
        }
        println!("note: {}", self.ivars().borrow().list_note.as_ref().map(|l| l.stringValue().to_string()).unwrap_or_default());
    }

    /// Ask for a desktop and a name, and set it up.
    fn new_machine(&self) {
        let (mtm, there) = (self.mtm(), all());
        let target: &AnyObject = self.as_ref();
        let names: Vec<String> = NEW_ORDER.iter().map(|d| app::new_name(&there, *d)).collect();
        let first = ANSWER.lock().unwrap().as_ref().and_then(|a| a.desktop).unwrap_or(0);
        let mut desktops = vec![];
        let choices: Vec<_> = NEW_ORDER
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let b = unsafe { NSButton::radioButtonWithTitle_target_action(&ns(d.listed()), Some(target), Some(sel!(desktopPicked:)), mtm) };
                b.setTag(i as isize);
                b.setFont(Some(&NSFont::systemFontOfSize(13.0)));
                b.setState(state(i == first));
                desktops.push(b.clone());
                (b, label(mtm, text::about_desktop(*d), 11.0, false, Some(NSColor::secondaryLabelColor())))
            })
            .collect();
        // radio buttons take turns when they are in one view: each text is beside its button, not in a stack of its own
        let views: Vec<&NSView> = choices.iter().flat_map(|(b, l)| [&***b as &NSView, &***l as &NSView]).collect();
        let list = vstack(mtm, &views, 3.0);
        for (b, l) in &choices {
            l.setPreferredMaxLayoutWidth(QUESTION - 20.0);
            l.leadingAnchor().constraintEqualToAnchor_constant(&list.leadingAnchor(), 20.0).setActive(true);
            b.leadingAnchor().constraintEqualToAnchor(&list.leadingAnchor()).setActive(true);
            list.setCustomSpacing_afterView(9.0, l);
        }
        list.setEdgeInsets(NSEdgeInsets { top: 0.0, left: 0.0, bottom: 10.0, right: 0.0 });
        self.ivars().borrow_mut().new = Some(NewSheet { names: names.clone(), field: NSTextField::new(mtm) });
        let name =
            self.ask_name("New Linux", "Which desktop? You can add others later, each in a machine of its own.", "Set Up", &names[first], Some(&list), &|n| {
                app::check_name(&there, "", n)
            });
        let picked = desktops.iter().position(|b| b.state() == NSControlStateValueOn).unwrap_or(0);
        self.ivars().borrow_mut().new = None;
        let Some(name) = name else { return };
        match Config::create(NEW_ORDER[picked], &name, None) {
            Err(e) => shared(|s| s.note = format!("⚠️ {}", upper(&e))),
            Ok(c) => {
                self.follow();
                self.enter(&c.machine, 0);
                self.handle(act::LAUNCH);
            }
        }
    }

    /// Ask for a machine's name, until it is one or the user gives up. `above`: what else is asked.
    fn ask_name(
        &self,
        title: &str,
        text: &str,
        ok: &str,
        start: &str,
        above: Option<&NSView>,
        check: &dyn Fn(&str) -> Result<String, String>,
    ) -> Option<String> {
        let mtm = self.mtm();
        let (mut now, mut wrong) = (start.to_string(), String::new());
        loop {
            let field = NSTextField::new(mtm);
            field.setStringValue(&ns(&now));
            field.setPlaceholderString(Some(&ns("Name")));
            field.setAccessibilityLabel(Some(&ns("Name")));
            size(&field, Some(QUESTION), None);
            let mut views: Vec<&NSView> = vec![];
            let caption = label(mtm, "Name", 11.0, false, Some(NSColor::secondaryLabelColor()));
            if let Some(v) = above {
                views.extend([v, &caption]);
            }
            views.push(&field);
            let why = label(mtm, &wrong, 11.0, false, Some(NSColor::systemRedColor()));
            why.setPreferredMaxLayoutWidth(QUESTION);
            if !wrong.is_empty() {
                views.push(&why);
            }
            let all = vstack(mtm, &views, 5.0);
            all.setEdgeInsets(NSEdgeInsets { top: 0.0, left: EDGE, bottom: 0.0, right: EDGE });
            size(&all, Some(QUESTION + 2.0 * EDGE), None);
            all.setFrameSize(all.fittingSize());
            let a = NSAlert::new(mtm);
            a.setMessageText(&ns(title));
            a.setInformativeText(&ns(text));
            a.setAccessoryView(Some(&all));
            a.addButtonWithTitle(&ns(ok));
            a.addButtonWithTitle(&ns("Cancel"));
            a.window().setInitialFirstResponder(Some(&field));
            if let Some(n) = &mut self.ivars().borrow_mut().new {
                n.field = field.clone();
            }
            let typed = ANSWER.lock().unwrap().as_mut().and_then(|a| a.text.take());
            typed.iter().for_each(|t| field.setStringValue(&ns(t)));
            if !ask(&a) {
                return None;
            }
            now = field.stringValue().to_string();
            match check(&now) {
                Ok(name) => return Some(name),
                Err(e) => wrong = e,
            }
            if ANSWER.lock().unwrap().as_ref().is_some_and(|a| a.text.is_none() && a.file.is_none()) {
                println!("! {wrong}");
                return None; // nobody is there to type another one
            }
        }
    }

    pub(super) fn configure_resources(&self, m: &str, cur: Resources, now: &str, running: bool) {
        let mtm = self.mtm();
        let popup = |items: Vec<String>, sel: usize| {
            let p = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), NSRect::ZERO, false);
            items.iter().for_each(|i| p.addItemWithTitle(&ns(i)));
            p.selectItemAtIndex(sel as isize);
            p
        };
        let idx = |v: &[u64], x: u64| v.iter().position(|y| *y == x).unwrap_or(0);
        let auto = Resources::default().on(vm::mac());
        let cpu =
            popup(CPU.iter().map(|c| if *c == 0 { format!("Automatic ({} cores)", auto.cpu) } else { format!("{c} cores") }).collect(), idx(CPU, cur.cpu));
        let mem = popup(
            MEM_GB.iter().map(|g| if *g == 0 { format!("Automatic ({} GiB)", auto.memory_mib >> 10) } else { format!("{g} GiB") }).collect(),
            idx(MEM_GB, cur.memory_mib / 1024),
        );
        let disk = popup(DISK_GB.iter().map(|g| if *g == 0 { "As it is".into() } else { format!("{g} GiB") }).collect(), 0);
        let col = |l: &str, p: &NSPopUpButton| vstack(mtm, &[&label(mtm, l, 11.0, false, Some(NSColor::secondaryLabelColor())), p], 4.0);
        let acc = hstack(mtm, &[&col("Processor", &cpu), &col("Memory", &mem), &col("Disk", &disk)], 12.0);
        acc.setFrameSize(NSSize::new(440.0, 50.0));
        let a = NSAlert::new(mtm);
        a.setMessageText(&ns("Machine resources"));
        a.setInformativeText(&ns(&format!("{now}\n\nA change applies when Linux starts. The disk can only grow, and takes only what is in it.")));
        a.setAccessoryView(Some(&acc));
        a.addButtonWithTitle(&ns(if running { "Save and Restart" } else { "Save" }));
        a.addButtonWithTitle(&ns("Cancel"));
        if !ask(&a) {
            return;
        }
        let r = Resources {
            cpu: CPU[cpu.indexOfSelectedItem().max(0) as usize],
            memory_mib: MEM_GB[mem.indexOfSelectedItem().max(0) as usize] * 1024,
            disk_bytes: DISK_GB[disk.indexOfSelectedItem().max(0) as usize] << 30,
        };
        let Some(o) = vm::require().ok() else { return };
        let m = m.to_string();
        work(&m.clone(), "Saving resources", move || {
            if running {
                app::stop_machine(&o, &m)?;
            }
            let saved = o.set_resources(&m, r);
            if running {
                app::boot(&o, &Config::of(&m))?;
            }
            saved?;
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
        for (m, why) in std::mem::take(&mut *vm::ENDED.lock().unwrap()) {
            side(&m, |s| s.message = format!("⚠️ {why}"));
        }
        let c = cfg();
        // covered, every 5 s: a program that presses buttons for someone (VoiceOver, Voice Control) would find them as they were
        static COVERED: AtomicU32 = AtomicU32::new(0);
        if VISIBLE.load(Ordering::SeqCst) || COVERED.fetch_add(1, Ordering::SeqCst).is_multiple_of(10) {
            let v = View::now(c, None);
            let ui = self.ivars().borrow();
            ui.draw_labels(&v);
            ui.draw_controls(&v);
            drop(ui);
            self.draw_list();
        }
        self.draw_menu();
    }

    fn draw_list(&self) {
        let (mtm, target): (_, &AnyObject) = (self.mtm(), self.as_ref());
        let (found, note) = shared(|s| (s.all.clone(), s.note.clone()));
        let Some(found) = found else { return };
        let today = text::day_of(std::time::SystemTime::now());
        let rows: Vec<_> = found.iter().flatten().map(|m| row(m, today)).collect();
        let ui = &mut *self.ivars().borrow_mut();
        let Some(list) = &ui.list else { return };
        let none = found.as_ref().is_ok_and(|a| a.is_empty());
        let empty = list.arrangedSubviews().is_empty();
        if empty || rows.iter().map(|r| &r.0).ne(ui.rows.iter().map(|r| &r.shows)) || none && !ui.rows.is_empty() {
            list.arrangedSubviews().iter().for_each(|v| v.removeFromSuperview());
            let mut b = Builder::new(mtm, target);
            let (views, new) = b.machines(rows.iter().map(|r| r.0.clone()).collect(), none);
            views.iter().for_each(|v| list.addArrangedSubview(v));
            ui.rows = new;
        }
        for (r, (_, text, progress)) in ui.rows.iter().zip(&rows) {
            if r.text.stringValue().to_string() != *text {
                r.text.setStringValue(&ns(text));
                r.text.setToolTip(text.starts_with('⚠').then(|| ns(text)).as_deref());
            }
            if let Some(b) = &r.bar {
                b.setDoubleValue(progress * 100.0);
            }
        }
        if let Some(l) = &ui.list_note {
            let say = found.err().map(|e| format!("⚠️ {}", upper(&e))).unwrap_or(note);
            let say = if say.is_empty() && none && app::had_orbstack() { ORBSTACK.into() } else { say };
            l.setStringValue(&ns(&say));
        }
    }

    /// The menu-bar item: all machines, then what can be done with the one used last.
    fn draw_menu(&self) {
        let (mtm, target): (_, &AnyObject) = (self.mtm(), self.as_ref());
        let (there, c) = (all(), Config::load());
        let named = there.iter().any(|m| m.name == c.machine);
        let ui = &mut *self.ivars().borrow_mut();
        let Some(menu) = ui.status_menu.clone() else { return };
        let now: Vec<_> = there.iter().map(|m| m.name.clone()).collect();
        if now != ui.items.iter().map(|i| i.0.clone()).collect::<Vec<_>>() {
            ui.items.drain(..).for_each(|i| menu.removeItem(&i.1));
            for (i, m) in now.into_iter().enumerate() {
                let it = menu_item(mtm, "", sel!(menuAct:), "");
                unsafe { it.setTarget(Some(target)) };
                it.setTag(act::ITEM + i as isize);
                menu.insertItem_atIndex(&it, i as isize);
                ui.items.push((m, it));
            }
        }
        for (m, (_, it)) in there.iter().zip(&ui.items) {
            it.setTitle(&ns(&format!("{} {}", row(m, 0).0.button.0, m.called)));
            it.setState(state(m.running())); // a tick: it runs
            it.setEnabled(m.problem.is_none() && !is_busy(&m.name));
        }
        let name = c.name.clone();
        let v = View::now(c, there.iter().find(|m| m.name == cfg().machine));
        for (k, it) in &ui.menu {
            let title = match *k {
                act::NEW => {
                    it.setHidden(!there.is_empty());
                    continue;
                }
                act::SHOW_WINDOW => continue,
                act::FULLSCREEN => format!("Full Screen: {name}"),
                act::CLOSE => format!("Shut Down {name}"),
                act::UPDATE => format!("Update {name}"),
                k if k == pref("camera") => format!("Mac Camera in {name}"),
                _ => format!("Mac Microphone in {name}"),
            };
            it.setTitle(&ns(&title));
            it.setHidden(!named);
            it.setEnabled(v.enabled(*k));
            it.setState(state(v.on(*k)));
        }
    }
}

const ORBSTACK: &str = "The Linux you had with Gnomac 0.3 is still in OrbStack, untouched. This version sets up a new one.";
/// The desktops as they are offered for a new machine
const NEW_ORDER: [provision::Desktop; 3] = [provision::Desktop::Kde, provision::Desktop::Gnome, provision::Desktop::Omarchy];
/// How wide a question's own fields are.
const QUESTION: f64 = 290.0;
/// An alert's own text begins this much further in than what is put into it.
const EDGE: f64 = 6.0;

/// Gnomac is in the Dock while its window is open, also in the Dock or hidden. Closed, Linux's window is enough, if there is one.
fn in_dock(window_open: bool, linux_runs: bool) -> bool {
    window_open || !linux_runs
}

/// How a machine is shown in the list: what its row is built from, its text, and how far its work is.
fn row(m: &Machine, today: i64) -> (Shows, String, f64) {
    let locked = app::setup_running(&m.name);
    let (busy, cancel, progress, message) = side(&m.name, |s| (s.busy.is_some(), s.cancel, s.progress, s.message.clone()));
    let (dot, text) = text::row_text(m, busy, &message, locked, today);
    let ok = m.problem.is_none() && !busy && !locked;
    let button = match () {
        _ if cancel => ("Cancel", act::CANCEL, true),
        _ if m.unfinished => ("Set Up", act::LAUNCH, ok),
        _ if m.running() => ("Show", act::LAUNCH, m.problem.is_none()),
        _ => ("Open", act::LAUNCH, ok),
    };
    let can = [m.running() && ok, !m.running() && !busy && !locked];
    let shows = Shows { machine: m.name.clone(), name: m.called.clone(), desktop: m.desktop, dot, button, can, bar: progress.is_some() };
    (shows, text, progress.unwrap_or(0.0))
}

/// A running machine that an older Gnomac set up and nobody was asked about yet.
pub(super) fn older_setup() -> Option<(Config, provision::Recorded)> {
    all().iter().filter(|m| m.running()).find_map(|m| {
        let (st, busy) = side(&m.name, |s| (s.status.clone(), s.busy.is_some()));
        // only after an app update: drift on the same version (a mutter update) shows in the status instead
        let st = st.filter(|st| st.running() && !busy && !st.locked && !UPGRADE_ASKED.lock().unwrap().contains(&m.name))?;
        let r = st.setup.filter(|r| r.installed && !r.complete() && r.other.is_none() && r.by.as_deref() != Some(env!("CARGO_PKG_VERSION")))?;
        Some((Config::of(&m.name), r))
    })
}

/// What a redraw shows.
struct View {
    c: Config,
    st: Status,
    busy: bool,
    update: Option<String>,
    login_item: bool,
    mac_layout: Option<String>,
    /// it is being made, and what is chosen now is still in time for it
    making: bool,
    /// its setup hasn't come to the end
    unfinished: bool,
    message: String,
    row: isize,
    marks: Vec<(&'static str, bool)>,
    apps: Vec<(&'static str, AppState)>,
}

impl View {
    /// `seen`: how it was found just now, fresher than its status
    fn now(c: Config, seen: Option<&Machine>) -> View {
        let unfinished = all().iter().any(|m| m.name == c.machine && m.unfinished);
        let (update, login_item, mac_layout) = shared(|s| (s.update.clone(), s.login_item, s.mac_layout.clone()));
        side(&c.machine.clone(), |s| {
            let mut st = s.status.clone().unwrap_or_default();
            if seen.is_some_and(|m| m.running() != st.running()) {
                st.machine = seen.cloned();
            }
            let (busy, marks, apps) = (s.busy.is_some(), s.marks.clone(), s.apps.clone());
            View { c, st, busy, update, login_item, mac_layout, making: s.cancel, unfinished, message: s.message.clone(), row: s.row, marks, apps }
        })
    }
    fn ready(&self) -> bool {
        self.st.vm().is_some()
    }
    fn idle(&self) -> bool {
        !self.busy && !self.st.locked
    }
    /// Can settings and apps be chosen?
    fn open(&self) -> bool {
        self.idle() || self.making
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
    /// Set up, but off: an import starts it, and says so if Linux lacks the app.
    fn sleeps(&self) -> bool {
        matches!(self.stage(), text::Stage::Stopped) && self.st.machine.is_some() && !self.st.unknown() && !self.unfinished
    }
    /// No Linux yet: apps are chosen now and installed at setup.
    fn before_setup(&self) -> bool {
        self.ready() && !self.st.unknown() && (self.st.machine.is_none() || self.st.setup.as_ref().is_some_and(|r| !r.installed))
    }
    /// can this button or menu item be used now?
    fn enabled(&self, k: isize) -> bool {
        let (st, act) = (&self.st, self.ready() && self.idle());
        match k {
            act::LOG | act::SHOW_WINDOW => true,
            act::FINDER => true,
            act::CANCEL => self.making,
            act::LAUNCH => act && !st.unknown(),
            act::RESTORE => act && st.snapshots.as_ref().is_some_and(|s| !s.is_empty()),
            act::CLOSE | act::FULLSCREEN => act && st.running(),
            act::REPAIR => act && !st.unknown(),
            act::RENAME | act::PRIVACY | act::NEW | act::BACK => true,
            act::DELETE => act && !st.running(),
            act::DOWNLOAD => self.update.is_some(),
            act::T3_IMPORT if !self.c.desktop.on_fedora() => false,
            act::CHROME_IMPORT | act::T3_IMPORT | act::SSH_IMPORT | act::GH_IMPORT if self.sleeps() => act,
            act::CHROME_IMPORT => act && self.st.installed() && (self.has("chrome") || !self.c.desktop.on_fedora()), // Omarchy comes with it
            act::T3_IMPORT => act && self.st.installed() && self.has("t3code"),
            act::SSH_IMPORT | act::GH_IMPORT => act && self.st.installed(),
            act::INSTALL => act && self.plan() != (vec![], vec![]) && (self.before_setup() || st.installed()),
            act::UNDO => self.idle(),
            k if k >= act::EXTRA => self.c.desktop.on_fedora() && self.open() && (self.before_setup() || act && self.st.installed()),
            act::PASSKEY => act && st.running() && st.installed(),
            _ => act && st.machine.is_some(),
        }
    }
    /// is this switch or menu item on?
    fn on(&self, k: isize) -> bool {
        match k {
            act::LOGIN => self.login_item,
            act::PASSKEY => self.c.passkey,
            k if k >= act::PREF => app::PREFS.get((k - act::PREF) as usize).is_some_and(|p| self.c.get(p.key)),
            _ => false,
        }
    }
    fn label(&self, k: isize) -> Option<String> {
        let (st, c) = (&self.st, &self.c);
        let update = self.update.as_deref();
        let message = &self.message;
        if k == text_row(self.row) && !message.is_empty() {
            return Some(message.clone());
        }
        Some(match k {
            lbl::APPS if !c.desktop.on_fedora() => format!("{} installs apps itself: Install in its menu (⌥ Space).", c.desktop.name()),
            lbl::APPS if st.locked && !self.known() => "Another setup, install or update of this machine is running.".into(),
            lbl::APPS if st.running() && !self.known() => "Looking at what is in Linux…".into(),
            lbl::APPS => text::apps_hint(self.stage(), self.plan() != (vec![], vec![])),
            lbl::AGENTS => "250 to 500 MB each. Sign in to them in Linux.".into(),
            lbl::IMPORT => text::import_hint(&c.name, self.stage(), self.unfinished),
            act::T3_IMPORT if !c.desktop.on_fedora() => format!("Not in {}.", c.desktop.name()),
            act::CHROME_IMPORT | act::T3_IMPORT if st.installed() && !self.enabled(k) && self.idle() && self.ready() => {
                format!("Needs {} in Linux: install it on the Apps page.", if k == act::T3_IMPORT { "T3 Code" } else { "Google Chrome" })
            }
            act::CHROME_IMPORT => "Sign-ins to most sites, saved passwords, bookmarks and history. Not Google accounts.".into(),
            act::T3_IMPORT => "Labs, threads, composer, sidebar and fonts, from the T3 web app.".into(),
            act::SSH_IMPORT => "A copy of the Mac's ~/.ssh. Import again to bring what changed.".into(),
            act::GH_IMPORT => "The GitHub CLI (gh) in Linux, signed in as you are on the Mac.".into(),
            k if k >= lbl::DONE => return None,
            k if k >= act::EXTRA => {
                let id = EXTRAS[(k - act::EXTRA) as usize].0;
                self.failure(id).unwrap_or_else(|| text::app_text(id).into())
            }
            lbl::STATUS => {
                if !message.is_empty() && (self.busy || message.starts_with('⚠')) {
                    message.clone()
                } else if self.unfinished && !st.running() && !st.locked {
                    "Setup isn't finished".into()
                } else {
                    text::status_text(st, c.desktop, &c.name)
                }
            }
            lbl::DETAIL => text::detail_text(st, c.desktop, update),
            lbl::KEYBOARD => text::keyboard_text(self.mac_layout.as_deref(), c.keyboard_match),
            lbl::DARK if c.desktop == provision::Desktop::Omarchy => "Omarchy has themes instead: Appearance, in its menu.".into(),
            lbl::DARK => "The desktop and its apps use the dark style.".into(),
            lbl::PASSKEY => text::passkey_text(c.passkey, crate::bridge::state(&c.machine)).into(),
            lbl::SHORTCUTS => text::shortcuts_text(c.cmd_capture, crate::keyboard::allowed()).into(),
            lbl::MACHINE => text::machine_text(st),
            lbl::NAME => c.name.clone(),
            lbl::FOLDER => format!("{}. Its folder on this Mac is \"{}\".", c.name, c.machine),
            lbl::DELETE if st.running() => "Shut Linux down first.".into(),
            lbl::DELETE => "Removes Linux and everything in it. Your Mac files stay.".into(),
            lbl::SNAPSHOTS => text::snapshots_text(st),
            lbl::SETUP => text::setup_text(st),
            lbl::RESOURCES => text::resources_text(st, vm::mac()),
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
        if let Some(b) = &self.launch {
            let (title, icon) = if v.unfinished { text::SET_UP } else { text::launch_button(&v.st) };
            b.setTitle(&ns(title));
            if self.launch_icon.replace(icon) != icon {
                b.setImage(symbol(icon, 14.0).as_deref());
            }
            b.setEnabled(v.enabled(act::LAUNCH));
        }
        if let Some(bar) = &self.bar {
            let progress = side(&v.c.machine, |s| s.progress);
            bar.setHidden(progress.is_none());
            bar.setDoubleValue(progress.unwrap_or(0.0) * 100.0);
        }
        let row = if v.busy { v.row } else { 0 };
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
                act::PASSKEY => v.enabled(*k),
                k if k == pref("launch_on_open") || k == pref("update_check") => true,
                k if k == pref("dark") && v.c.desktop == provision::Desktop::Omarchy => false,
                _ => v.open() && v.ready(),
            });
        }
        for (k, b) in &self.buttons {
            match *k {
                act::CANCEL => b.setHidden(!v.enabled(act::CANCEL)),
                act::INSTALL => {
                    let (remove, install) = v.plan();
                    b.setTitle(&ns(&text::change_button(install.len(), remove.len(), v.stage())));
                    b.setHidden(v.making); // it is under way
                }
                act::UNDO => b.setHidden(v.before_setup() || v.plan() == (vec![], vec![])),
                _ => {}
            }
            b.setEnabled(v.enabled(*k));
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

/// Change a machine's settings; a failure is shown. Returns the settings now in force.
fn save(machine: &str, change: impl FnOnce(&mut Config)) -> Option<Config> {
    Config::update(machine, change).map_err(|e| side(machine, |s| s.message = format!("⚠️ {e}"))).ok()
}

fn toggle_pref(m: &str, p: &'static app::Pref, running: bool) {
    if matches!(p.key, "camera" | "mic" | "cmd_capture" | "option_super") {
        let (on, name) = (!Config::of(m).get(p.key), m.to_string());
        if p.key == "cmd_capture" && on && !crate::keyboard::allowed() {
            crate::keyboard::ask_permission();
        }
        return work(m, "Switching", move || app::set_live(&vm::require()?, &name, p.key, on).map(|_| String::new()));
    }
    let Some(c) = save(m, |c| *(p.field)(c) ^= true) else { return };
    if p.in_guest && running {
        work(m, "Applying", move || app::apply_prefs(&vm::require()?, &c, p.key).map(|_| String::new()));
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
        save(&v.c.machine, |c| c.choose_extra(id, want));
        return;
    }
    side(&v.c.machine, |s| {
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

pub(super) fn upper(s: &str) -> String {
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
    let c = v.c.clone();
    work_in(&v.c.machine, act::INSTALL, "Changing the apps in Linux", move || {
        side(&c.machine, |s| s.apps = remove.iter().chain(&install).map(|id| (*id, AppState::Waiting)).collect());
        let mut i = 0;
        let mut goes = false; // the app at hand is being removed
        let all = vm::require().and_then(|o| {
            app::set_extras(&o, &c, &remove, &install, &mut |ev| match ev {
                provision::Event::Line(l) => log(l),
                provision::Event::App(id, None) => {
                    i += 1;
                    goes = remove.contains(&id);
                    side(&c.machine, |s| {
                        let what = if goes { "Removing" } else { "Installing" };
                        s.message = format!("{what} {}, {} of {n}…", provision::name_of(id), i.min(n));
                        s.progress = Some((i.min(n) - 1) as f64 / n as f64);
                        app_state(s, id, AppState::Working);
                    })
                }
                provision::Event::App(id, Some(Ok(()))) => changed(&c.machine, id, !goes),
                provision::Event::App(id, Some(Err(e))) => side(&c.machine, |s| app_state(s, id, AppState::Failed(e.clone()))),
                _ => {}
            })
        });
        side(&c.machine, |s| s.apps.retain(|a| matches!(a.1, AppState::Failed(_))));
        let (gone, new) = all?;
        let text = provision::summary(&gone, &new);
        if gone.iter().chain(&new).any(|a| a.1.is_err()) { Err(text) } else { Ok(text) }
    });
}

fn app_state(s: &mut Side, id: &'static str, state: AppState) {
    s.apps.retain(|a| a.0 != id);
    s.apps.push((id, state));
}

/// Shown now, not at the next look into the machine.
fn changed(machine: &str, id: &'static str, installed: bool) {
    side(machine, |s| {
        s.apps.retain(|a| a.0 != id);
        if let Some(r) = s.status.as_mut().and_then(|st| st.setup.as_mut()) {
            r.extras.retain(|e| *e != id);
            r.extras.extend(installed.then_some(id));
        }
        s.settle();
    });
}

fn update_system(o: &Vm, c: &Config) -> Result<String, String> {
    app::update(o, c, &mut |ev| match ev {
        provision::Event::Step { index, total, title, .. } => {
            side(&c.machine, |s| s.message = format!("Updating, then checking setup {} of {total}: {title}", index + 1))
        }
        provision::Event::Line(l) => {
            log(l);
            side(&c.machine, |s| s.message = format!("Updating: {}", l.chars().take(80).collect::<String>()));
        }
        provision::Event::App(..) | provision::Event::Making(_) | provision::Event::Percent(_) => {}
    })
}

/// Said before what needs Linux off.
const SHUTS_DOWN: &str = "Linux shuts down first: programs with unsaved work ask about it.";

/// Work on a machine; returns what to tell the user.
type Action = Box<dyn FnOnce(&Vm, &Config) -> Result<String, String> + Send>;
type Import = (&'static str, Action);

/// One of the Apps page's imports, after asking what must be asked. None: cancelled, or not possible (the user was told).
fn import(mtm: MainThreadMarker, machine: &str, tag: isize) -> Option<Import> {
    Some(match tag {
        act::CHROME_IMPORT => {
            let p = chrome_profile_picker(mtm, machine)?;
            (
                "Importing from Mac Chrome",
                Box::new(move |o, c| crate::chrome::import(o, &c.machine, &p).map(|s| format!("Imported {s}. {}", crate::chrome::GOOGLE_NOTE))),
            )
        }
        act::SSH_IMPORT => ("Copying SSH keys", Box::new(|o, c| crate::dotfiles::ssh(o, &c.machine).map(|s| format!("Imported {s}.")))),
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
            ("Importing GitHub CLI", Box::new(|o, c| crate::dotfiles::gh(o, &c.machine).map(|s| format!("Imported {s}."))))
        }
        _ => {
            if crate::chrome::profiles().is_err_and(|e| e == crate::chrome::BLOCKED) {
                ask_for_chrome(mtm, machine, act::T3_IMPORT);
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
            ("Importing T3 settings", Box::new(|o, c| crate::t3::import(o, &c.machine).map(|s| format!("Imported {s}. Open T3 Code in Linux."))))
        }
    })
}

/// Which Mac Chrome profile to import (its folder name), after saying what the import does. None: cancelled, or
/// nothing to import (the user was told).
fn chrome_profile_picker(mtm: MainThreadMarker, machine: &str) -> Option<String> {
    let profiles = crate::chrome::profiles();
    let a = NSAlert::new(mtm);
    a.setMessageText(&ns("Import from Mac Chrome"));
    let profiles = match profiles {
        Ok(p) if !p.is_empty() => p,
        Err(e) if e == crate::chrome::BLOCKED => {
            ask_for_chrome(mtm, machine, act::CHROME_IMPORT);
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
    if !ask(&a) {
        return None;
    }
    profiles.get(pick.indexOfSelectedItem().max(0) as usize).map(|p| p.0.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_linux_leaves_gnomac_in_the_dock() {
        assert!(in_dock(true, true) && in_dock(true, false) && in_dock(false, false));
        assert!(!in_dock(false, true));
    }

    #[test]
    fn marks_on_the_apps_page() {
        // the marks are kept for each machine: one test for all of it
        let view = |extras: &[&'static str]| {
            let setup = provision::Recorded { installed: true, extras: extras.to_vec(), ..Default::default() };
            side("t", |s| {
                s.status = Some(Status { setup: Some(setup), ..Default::default() });
                s.settle();
            });
            View::now(Config { machine: "t".into(), ..Config::default() }, None)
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
        side("t", |s| s.marks.clear());
        assert_eq!(click("opencodeapp", &both), (vec!["opencodeapp"], vec![]));
        let text = removal(&view(&both), &["opencodeapp"]);
        assert_eq!(text, "OpenCode: desktop app\n\nOpenCode stays in the terminal.\nSettings and sign-ins stay in Linux.");
        assert_eq!(click("codex", &both), (vec!["codex", "opencodeapp"], vec![]));
        let text = removal(&view(&both), &["codex", "opencodeapp"]);
        assert!(text.starts_with("Codex: terminal command\nOpenCode: desktop app\n\nThe Codex desktop app stays.\nOpenCode stays"), "{text}");
        click("opencode", &both);
        assert!(!removal(&view(&both), &view(&both).plan().0).contains("OpenCode stays"), "all of it goes");
        side("t", |s| s.marks = vec![("chrome", true), ("whatsapp", true), ("omp", false)]);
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
        side("t", |s| s.apps = vec![("codexapp", AppState::Failed("no network".into()))]);
        let v = view(&[]);
        assert_eq!((v.failure("codex").as_deref(), v.status("codexapp").0), (Some("⚠️ Desktop app: no network"), "Failed"));
        let v = view(&["codexapp"]);
        assert_eq!((v.failure("codex"), v.status("codexapp").0), (None, "Installed"));
    }
}
