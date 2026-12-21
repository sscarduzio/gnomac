//! Widget helpers and the window's pages.
use super::*;

pub(super) fn symbol(name: &str, size: f64) -> Option<Retained<NSImage>> {
    let img = NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(name), None)?;
    let conf = NSImageSymbolConfiguration::configurationWithPointSize_weight(size, unsafe { NSFontWeightSemibold });
    img.imageWithSymbolConfiguration(&conf)
}

pub(super) fn label(mtm: MainThreadMarker, text: &str, size: f64, bold: bool, color: Option<Retained<NSColor>>) -> Retained<NSTextField> {
    let l = NSTextField::wrappingLabelWithString(&ns(text), mtm);
    let font = if bold { NSFont::boldSystemFontOfSize(size) } else { NSFont::systemFontOfSize(size) };
    l.setFont(Some(&font));
    if let Some(c) = color {
        l.setTextColor(Some(&c));
    }
    l.setSelectable(false);
    l
}

pub(super) fn stack(mtm: MainThreadMarker, views: &[&NSView], spacing: f64, o: NSUserInterfaceLayoutOrientation) -> Retained<NSStackView> {
    let s = NSStackView::stackViewWithViews(&NSArray::from_slice(views), mtm);
    s.setOrientation(o);
    s.setSpacing(spacing);
    s
}

pub(super) fn vstack(mtm: MainThreadMarker, views: &[&NSView], spacing: f64) -> Retained<NSStackView> {
    let s = stack(mtm, views, spacing, NSUserInterfaceLayoutOrientation::Vertical);
    s.setAlignment(NSLayoutAttribute::Leading);
    s
}

pub(super) fn hstack(mtm: MainThreadMarker, views: &[&NSView], spacing: f64) -> Retained<NSStackView> {
    stack(mtm, views, spacing, NSUserInterfaceLayoutOrientation::Horizontal)
}

pub(super) fn size(v: &NSView, w: Option<f64>, h: Option<f64>) {
    if let Some(w) = w {
        v.widthAnchor().constraintEqualToConstant(w).setActive(true);
    }
    if let Some(h) = h {
        v.heightAnchor().constraintEqualToConstant(h).setActive(true);
    }
}

/// Give `v` a rounded, filled (optionally bordered) backing layer. The view keeps its own auto-layout size.
pub(super) fn style(v: &NSView, fill: &NSColor, radius: f64, border: bool) {
    v.setWantsLayer(true);
    let Some(layer) = v.layer() else { return };
    let cg = |c: &NSColor| -> *mut std::ffi::c_void { unsafe { msg_send![c, CGColor] } };
    let layer: &AnyObject = layer.as_ref();
    unsafe {
        let _: () = msg_send![layer, setCornerRadius: radius];
        let _: () = msg_send![layer, setBackgroundColor: cg(fill)];
        let _: () = msg_send![layer, setBorderWidth: if border { 1.0f64 } else { 0.0 }];
        let _: () = msg_send![layer, setBorderColor: cg(&NSColor::separatorColor())];
    }
}

/// Colored rounded square with a white SF Symbol, like System Settings.
pub(super) fn tile(mtm: MainThreadMarker, sym: &str, color: &NSColor, side: f64) -> Retained<NSImageView> {
    let iv = NSImageView::new(mtm);
    if let Some(img) = symbol(sym, side * 0.5) {
        iv.setImage(Some(&img));
    }
    iv.setContentTintColor(Some(&NSColor::whiteColor()));
    size(&iv, Some(side), Some(side));
    style(&iv, color, side * 0.24, false);
    iv
}

pub(super) fn card(mtm: MainThreadMarker, rows: &[Retained<NSView>]) -> Retained<NSStackView> {
    let mut views: Vec<Retained<NSView>> = vec![];
    for (i, r) in rows.iter().enumerate() {
        if i > 0 {
            let sep = NSBox::new(mtm);
            sep.setBoxType(NSBoxType::Separator);
            size(&sep, Some(CARD - 72.0), None);
            let pad = hstack(mtm, &[&sep], 0.0);
            pad.setEdgeInsets(NSEdgeInsets { top: 0.0, left: 60.0, bottom: 0.0, right: 12.0 });
            views.push(pad.into_super());
        }
        views.push(r.clone());
    }
    let refs: Vec<&NSView> = views.iter().map(|v| v.as_ref()).collect();
    let s = vstack(mtm, &refs, 0.0);
    style(&s, &NSColor::colorWithWhite_alpha(0.5, 0.07), 12.0, true);
    size(&s, Some(CARD), None);
    s
}

pub(super) struct Builder<'a> {
    mtm: MainThreadMarker,
    target: &'a AnyObject,
    ui: Ui,
}

impl Builder<'_> {
    fn lbl(&mut self, key: isize, l: &Retained<NSTextField>) {
        self.ui.labels.push((key, l.clone()));
    }

    fn switch(&mut self, tag: isize) -> Retained<NSView> {
        let s = NSSwitch::new(self.mtm);
        unsafe {
            s.setTarget(Some(self.target));
            s.setAction(Some(sel!(act:)));
        }
        s.setTag(tag);
        self.ui.switches.push((tag, s.clone()));
        s.into_super().into_super()
    }

    fn button(&mut self, title: &str, tag: isize) -> Retained<NSButton> {
        let b = unsafe { NSButton::buttonWithTitle_target_action(&ns(title), Some(self.target), Some(sel!(act:)), self.mtm) };
        b.setTag(tag);
        self.ui.buttons.push((tag, b.clone()));
        b
    }

    /// Icon tile, title, subtitle (optionally live-updated under `key`), and a control on the right.
    fn row(&mut self, sym: &str, color: Retained<NSColor>, title: &str, sub: &str, key: Option<isize>, control: Option<Retained<NSView>>) -> Retained<NSView> {
        let mtm = self.mtm;
        let t = label(mtm, title, 14.0, false, None);
        let s = label(mtm, sub, 12.0, false, Some(NSColor::secondaryLabelColor()));
        s.setPreferredMaxLayoutWidth(CARD - 250.0);
        if let Some(k) = key {
            self.lbl(k, &s);
        }
        let texts = vstack(mtm, &[&t, &s], 2.0);
        texts.setHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
        let ic = tile(mtm, sym, &color, 32.0);
        let mut v: Vec<&NSView> = vec![&ic, &texts];
        if let Some(c) = &control {
            v.push(c);
        }
        let r = hstack(mtm, &v, 14.0);
        r.setEdgeInsets(NSEdgeInsets { top: 12.0, left: 16.0, bottom: 12.0, right: 16.0 });
        size(&r, Some(CARD), None);
        r.into_super()
    }
}

pub(super) fn section(mtm: MainThreadMarker, title: &str) -> Retained<NSView> {
    let l = label(mtm, title, 15.0, true, None);
    let s = hstack(mtm, &[&l], 0.0);
    s.setEdgeInsets(NSEdgeInsets { top: 14.0, left: 4.0, bottom: 0.0, right: 0.0 });
    s.into_super()
}

pub(super) fn view<T: AsRef<NSView>>(v: &T) -> Retained<NSView> {
    v.as_ref().retain()
}

pub fn run() {
    let mtm = MainThreadMarker::new().expect("main thread");
    let c = cfg();
    let ns_app = NSApplication::sharedApplication(mtm);
    ns_app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            mtm.alloc(),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(W, H)),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::FullSizeContentView,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&ns("Gnomac"));
    window.setTitlebarAppearsTransparent(true);
    window.setTitleVisibility(NSWindowTitleVisibility::Hidden);

    let ctrl = mtm.alloc::<Controller>().set_ivars(RefCell::new(Ui::default()));
    let ctrl: Retained<Controller> = unsafe { msg_send![super(ctrl), init] };
    let target: &AnyObject = ctrl.as_ref();
    let mut b = Builder { mtm, target, ui: Ui::default() };

    // ----- Home -----
    let icon = NSImageView::new(mtm);
    if let Some(img) = ns_app.applicationIconImage() {
        icon.setImage(Some(&img));
    }
    size(&icon, Some(150.0), Some(150.0));
    let title = label(mtm, "Gnomac", 34.0, true, None);
    let status = label(mtm, "Checking for OrbStack…", 15.0, false, Some(NSColor::secondaryLabelColor()));
    status.setPreferredMaxLayoutWidth(400.0);
    b.lbl(lbl::STATUS, &status);
    let detail = label(mtm, "", 12.5, false, Some(NSColor::tertiaryLabelColor()));
    b.lbl(lbl::DETAIL, &detail);
    let launch = unsafe { NSButton::buttonWithTitle_target_action(&ns("Launch GNOME"), Some(target), Some(sel!(act:)), mtm) };
    launch.setTag(act::LAUNCH);
    launch.setKeyEquivalent(&ns("\r")); // default button: drawn in the accent color
    launch.setControlSize(NSControlSize::Large);
    launch.setImagePosition(NSCellImagePosition::ImageLeft);
    launch.setFont(Some(&NSFont::systemFontOfSize(15.0)));
    b.ui.launch = Some(launch.clone());
    let bar = NSProgressIndicator::new(mtm);
    bar.setIndeterminate(false);
    bar.setHidden(true);
    size(&bar, Some(220.0), None);
    b.ui.bar = Some(bar.clone());
    let launch_row = hstack(mtm, &[&launch, &bar], 14.0);
    let texts = vstack(mtm, &[&title, &status, &detail, &launch_row], 6.0);
    texts.setCustomSpacing_afterView(14.0, &detail);
    let hero_in = hstack(mtm, &[&icon, &texts], 26.0);
    hero_in.setEdgeInsets(NSEdgeInsets { top: 24.0, left: 24.0, bottom: 24.0, right: 24.0 });
    size(&hero_in, Some(CARD), None);
    style(&hero_in, &NSColor::colorWithWhite_alpha(0.5, 0.07), 14.0, true);
    let hero = hero_in;

    let layout_name = app::mac_layout().unwrap_or_else(|| "the Mac's".into());
    let quick = [
        {
            let s = b.switch(pref("immersive"));
            b.row(
                "arrow.up.left.and.arrow.down.right",
                NSColor::blackColor(),
                "Immersive Mode",
                "GNOME opens filling the screen. Takes effect the next time it opens.",
                None,
                Some(s),
            )
        },
        {
            let s = b.switch(pref("keyboard_match"));
            b.row(
                "keyboard.fill",
                NSColor::systemIndigoColor(),
                "Mac Keyboard Layout",
                &format!("Linux uses {layout_name} layout"),
                Some(lbl::KEYBOARD),
                Some(s),
            )
        },
        {
            let s = b.switch(pref("cmd_capture"));
            b.row("command", NSColor::systemOrangeColor(), "Cmd as Super in Full Screen", "", Some(lbl::CMD), Some(s))
        },
        {
            let p = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), NSRect::ZERO, false);
            for d in crate::provision::DESKTOPS {
                p.addItemWithTitle(&ns(d.name()));
            }
            unsafe {
                p.setTarget(Some(b.target));
                p.setAction(Some(sel!(act:)));
            }
            p.setTag(act::DESKTOP);
            b.ui.desktop = Some(p.clone());
            b.row(
                "rectangle.stack.fill",
                NSColor::systemIndigoColor(),
                "Desktop",
                "GNOME or KDE Plasma. Each has its own machine: switching keeps the other one as it is.",
                None,
                Some(view(&p)),
            )
        },
        {
            let s = b.switch(pref("dark"));
            b.row("circle.lefthalf.filled", NSColor::darkGrayColor(), "Dark Style", "The desktop and its apps use the dark style.", None, Some(s))
        },
        {
            let bt = b.button("Configure…", act::RESOURCES);
            b.row("cpu", NSColor::systemPinkColor(), "Resources", "", Some(lbl::RESOURCES), Some(view(&bt)))
        },
    ];
    let home = vec![view(&hero), section(mtm, "Quick Settings"), view(&card(mtm, &quick))];

    // ----- Apps -----
    let mut app_rows = vec![];
    for (i, (id, name)) in EXTRAS.iter().enumerate() {
        let (sym, color, sub) = match *id {
            "chrome" => (
                "globe",
                NSColor::systemOrangeColor(),
                "Google's official arm64 build, kept up to date by dnf. GPU-accelerated; sees the Mac camera through the bridge.",
            ),
            _ => ("chevron.left.forwardslash.chevron.right", NSColor::systemGreenColor(), "The official arm64 AppImage, checksum-verified. Updates itself."),
        };
        let s = b.switch(act::EXTRA + i as isize);
        app_rows.push(b.row(sym, color, name, sub, None, Some(s)));
        if *id == "chrome" {
            let bt = b.button("Import…", act::CHROME_IMPORT);
            app_rows.push(b.row(
                "key.fill",
                NSColor::systemYellowColor(),
                "Import from Mac Chrome",
                "Your Mac Chrome logins, saved passwords, bookmarks and history, so you don't sign in again in Linux.",
                None,
                Some(view(&bt)),
            ));
        } else if *id == "t3code" {
            let bt = b.button("Import…", act::T3_IMPORT);
            app_rows.push(b.row(
                "slider.horizontal.3",
                NSColor::systemPurpleColor(),
                "Import from Mac T3",
                "Your T3 web app preferences: labs, threads, composer, sidebar, fonts.",
                None,
                Some(view(&bt)),
            ));
        }
    }
    let bt = b.button("Import", act::SSH_IMPORT);
    app_rows.push(b.row(
        "key.horizontal.fill",
        NSColor::systemGrayColor(),
        "SSH keys and config",
        "Links your Mac's ~/.ssh into Linux: same keys and hosts, always current. Optional.",
        None,
        Some(view(&bt)),
    ));
    let bt = b.button("Import…", act::GH_IMPORT);
    app_rows.push(b.row(
        "terminal.fill",
        NSColor::systemIndigoColor(),
        "GitHub CLI",
        "Installs gh in Linux with your Mac settings and github.com sign-in. Optional.",
        None,
        Some(view(&bt)),
    ));
    app_rows.push(b.row(
        "bag.fill",
        NSColor::systemBlueColor(),
        "Everything else",
        "Install from Software inside GNOME (Flathub and Fedora). No password needed. Turning an app off here does not uninstall it.",
        None,
        None,
    ));
    let apps = vec![view(&card(mtm, &app_rows))];

    // ----- Permissions -----
    let perm = [
        {
            let s = b.switch(act::CAMERA);
            b.row(
                "camera.fill",
                NSColor::systemGreenColor(),
                "Mac Camera",
                "Appears in Linux as \"Mac Camera\" while on. macOS asks once for permission.",
                None,
                Some(s),
            )
        },
        {
            let s = b.switch(act::MIC);
            b.row(
                "mic.fill",
                NSColor::systemRedColor(),
                "Mac Microphone",
                "Appears in Linux as \"Mac Microphone\" while on. OrbStack's own microphone records silence.",
                None,
                Some(s),
            )
        },
        b.row("speaker.wave.2.fill", NSColor::systemPinkColor(), "Sound", "Plays through the Mac's speakers out of the box.", None, None),
        b.row(
            "lock.open.fill",
            NSColor::systemGrayColor(),
            "No Linux Passwords",
            "Your Mac account is the security boundary: installing software or changing settings in Linux never asks for a password.",
            None,
            None,
        ),
    ];
    let permissions = vec![view(&card(mtm, &perm))];

    // ----- Sharing -----
    let files_bt = b.button("Show in Finder", act::FINDER);
    let clip = b.switch(pref("clipboard"));
    let share = [
        b.row(
            "doc.on.clipboard",
            NSColor::systemIndigoColor(),
            "Share Clipboard",
            "KDE Plasma: text and images copied on the Mac paste in Linux, and back. Passwords copied from a password manager stay on the Mac. GNOME shares the clipboard by itself.",
            None,
            Some(clip),
        ),
        b.row(
            "house.fill",
            NSColor::systemTealColor(),
            "Mac Home in Linux",
            &format!("{} has the same path inside Linux, and is \"Mac Home\" in Files.", app::mac_home()),
            None,
            None,
        ),
        b.row("externaldrive.fill", NSColor::systemBlueColor(), "Linux Files on the Mac", "", Some(lbl::LINUX_FILES), Some(view(&files_bt))),
    ];
    let sharing = vec![view(&card(mtm, &share))];

    // ----- Network -----
    let net = [
        b.row("globe", NSColor::systemBlueColor(), "Hostname", "", Some(lbl::HOST), None),
        b.row("point.3.connected.trianglepath.dotted", NSColor::systemIndigoColor(), "Address", "", Some(lbl::IP), None),
        b.row(
            "wifi",
            NSColor::systemGreenColor(),
            "Online for Apps",
            "Linux uses the Mac's connection; apps always see it as online (NetworkManager is off).",
            None,
            None,
        ),
    ];
    let network = vec![view(&card(mtm, &net))];

    // ----- Machine -----
    let snapshots = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), NSRect::ZERO, false);
    size(&snapshots, Some(210.0), None);
    b.ui.snapshots = Some(snapshots.clone());
    let restore = b.button("Restore…", act::RESTORE);
    let take = b.button("Take", act::SNAPSHOT);
    let snap_controls = hstack(mtm, &[&snapshots, &restore, &take], 6.0);
    let start_stop = b.button("Start", act::START_STOP);
    let res_bt = b.button("Configure…", act::RESOURCES);
    let export = b.button("Export…", act::EXPORT);
    let repair = b.button("Repair", act::REPAIR);
    let close = b.button("Close GNOME", act::CLOSE);
    let delete = b.button("Delete…", act::DELETE);
    let mach = [
        b.row("cpu.fill", NSColor::systemPurpleColor(), "State", "", Some(lbl::MACHINE), Some(view(&hstack(mtm, &[&close, &start_stop], 6.0)))),
        b.row("slider.horizontal.3", NSColor::systemPinkColor(), "Resources", "", Some(lbl::RESOURCES), Some(view(&res_bt))),
        b.row("clock.arrow.circlepath", NSColor::systemOrangeColor(), "Snapshots", "", Some(lbl::SNAPSHOTS), Some(view(&snap_controls))),
        b.row(
            "archivebox.fill",
            NSColor::systemBrownColor(),
            "Backup",
            "A full copy of the machine to ~/gnomac backups (OrbStack can import it).",
            None,
            Some(view(&export)),
        ),
        b.row("wrench.and.screwdriver.fill", NSColor::systemGrayColor(), "Setup", "", Some(lbl::SETUP), Some(view(&repair))),
        b.row("trash.fill", NSColor::systemRedColor(), "Delete Machine", "Removes Linux and everything in it. Your Mac files stay.", None, Some(view(&delete))),
    ];
    let machine = vec![view(&card(mtm, &mach))];

    // ----- Startup -----
    let start = [
        {
            let s = b.switch(act::LOGIN);
            b.row(
                "person.crop.circle.fill",
                NSColor::systemBlueColor(),
                "Open Gnomac at Login",
                "Gnomac starts with your Mac (menu bar item and window).",
                None,
                Some(s),
            )
        },
        {
            let s = b.switch(pref("launch_on_open"));
            b.row("play.circle.fill", NSColor::systemGreenColor(), "Launch GNOME When Gnomac Opens", "Skip the Launch click.", None, Some(s))
        },
        {
            let s = b.switch(pref("update_check"));
            b.row(
                "arrow.down.circle.fill",
                NSColor::systemTealColor(),
                "Check for New Versions",
                "Once a day Gnomac asks GitHub (api.github.com) for its latest release. Nothing about you or your Mac is sent.",
                None,
                Some(s),
            )
        },
        {
            let d = b.button("Download", act::DOWNLOAD);
            b.row("shippingbox.fill", NSColor::systemIndigoColor(), "Version", "", Some(lbl::NEW_VERSION), Some(view(&d)))
        },
        {
            let s = b.switch(pref("autostart"));
            b.row(
                "power",
                NSColor::systemGrayColor(),
                "GNOME Starts with the Machine",
                "GNOME comes back by itself after OrbStack or the Mac restarts.",
                None,
                Some(s),
            )
        },
    ];
    let startup = vec![view(&card(mtm, &start))];

    // ----- assemble: sidebar | content -----
    let content = NSView::new(mtm);
    content.setFrame(NSRect::new(NSPoint::new(SIDEBAR, 0.0), NSSize::new(W - SIDEBAR, H)));
    let page_title = label(mtm, "Home", 20.0, true, None);
    b.ui.page_title = Some(page_title.clone());
    for page in [home, apps, permissions, sharing, network, machine, startup] {
        let p = NSStackView::new(mtm);
        p.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        p.setAlignment(NSLayoutAttribute::Leading);
        p.setSpacing(14.0);
        p.setEdgeInsets(NSEdgeInsets { top: 90.0, left: 40.0, bottom: 20.0, right: 40.0 });
        p.setFrame(content.bounds());
        for v in &page {
            p.addView_inGravity(v, NSStackViewGravity::Top);
        }
        content.addSubview(&p);
        b.ui.pages.push(p);
    }
    let title_holder = hstack(mtm, &[&page_title], 0.0);
    title_holder.setFrame(NSRect::new(NSPoint::new(44.0, H - 70.0), NSSize::new(400.0, 40.0)));
    content.addSubview(&title_holder);

    let sidebar = NSVisualEffectView::new(mtm);
    sidebar.setMaterial(NSVisualEffectMaterial::Sidebar);
    sidebar.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    sidebar.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(SIDEBAR, H)));
    let side = NSStackView::new(mtm);
    side.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    side.setAlignment(NSLayoutAttribute::Leading);
    side.setSpacing(6.0);
    side.setEdgeInsets(NSEdgeInsets { top: 60.0, left: 16.0, bottom: 20.0, right: 16.0 });
    side.setFrame(sidebar.bounds());
    for (i, (name, sym, color)) in PAGES.iter().enumerate() {
        let t = tile(mtm, sym, &color(), 26.0);
        let l = label(mtm, name, 14.0, false, None);
        let row = hstack(mtm, &[&t, &l], 10.0);
        row.setEdgeInsets(NSEdgeInsets { top: 5.0, left: 8.0, bottom: 5.0, right: 8.0 });
        size(&row, Some(SIDEBAR - 32.0), None);
        let item = row;
        let g = unsafe { NSClickGestureRecognizer::initWithTarget_action(mtm.alloc(), Some(target), Some(sel!(page:))) };
        item.addGestureRecognizer(&g);
        side.addView_inGravity(&item, NSStackViewGravity::Top);
        if i == 0 {
            side.setCustomSpacing_afterView(16.0, &item); // Home stands apart, as in Settings apps
        }
        b.ui.sidebar.push((item, l));
    }
    let version = label(mtm, &format!("Version {}", env!("CARGO_PKG_VERSION")), 12.0, false, Some(NSColor::secondaryLabelColor()));
    let log_bt = b.button("Show Log…", act::LOG);
    log_bt.setBordered(false);
    log_bt.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    let footer = vstack(mtm, &[&version, &log_bt], 2.0);
    footer.setEdgeInsets(NSEdgeInsets { top: 0.0, left: 12.0, bottom: 0.0, right: 0.0 });
    side.addView_inGravity(&footer, NSStackViewGravity::Bottom);
    sidebar.addSubview(&side);

    let root = NSView::new(mtm);
    root.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(W, H)));
    root.addSubview(&sidebar);
    root.addSubview(&content);
    window.setContentView(Some(&root));
    b.ui.window = Some(window.clone());

    // ----- menu-bar item -----
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    let mut item = |title: &str, tag: isize, key: &str| {
        let it = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(title), Some(sel!(menuAct:)), &ns(key)) };
        unsafe { it.setTarget(Some(target)) };
        it.setTag(tag);
        b.ui.menu.push((tag, it.clone()));
        menu.addItem(&it);
        it
    };
    item("Launch GNOME", act::LAUNCH, "");
    let fs = item("Full Screen", act::FULLSCREEN, "f");
    fs.setKeyEquivalentModifierMask(NSEventModifierFlags::Control | NSEventModifierFlags::Option | NSEventModifierFlags::Command);
    hotkey::register(target.retain(), fs);
    item("Close GNOME", act::CLOSE, "");
    item("Update System", act::UPDATE, "");
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    item("Mac Camera in Linux", act::CAMERA, "");
    item("Mac Microphone in Linux", act::MIC, "");
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    item("Show Gnomac", act::SHOW_WINDOW, "");
    menu.addItem(&*unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns("Quit Gnomac"), Some(sel!(terminate:)), &ns("q")) });
    let status_item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(sb) = status_item.button(mtm) {
        match symbol("macwindow.on.rectangle", 14.0) {
            Some(img) => {
                img.setTemplate(true);
                sb.setImage(Some(&img));
            }
            None => sb.setTitle(&ns("Gnomac")),
        }
    }
    status_item.setMenu(Some(&menu));

    // ----- app menu: Close Window (⌘W), Quit (⌘Q) -----
    let main_menu = NSMenu::new(mtm);
    let app_item = NSMenuItem::new(mtm);
    let app_menu = NSMenu::new(mtm);
    for (t, s, k) in [("Close Window", sel!(performClose:), "w"), ("Quit Gnomac", sel!(terminate:), "q")] {
        app_menu.addItem(&*unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(t), Some(s), &ns(k)) });
    }
    app_item.setSubmenu(Some(&app_menu));
    main_menu.addItem(&app_item);
    ns_app.setMainMenu(Some(&main_menu));

    *ctrl.ivars().borrow_mut() = b.ui;
    // GNOMAC_PAGE=n opens on page n (docs screenshots)
    ctrl.show_page(std::env::var("GNOMAC_PAGE").ok().and_then(|p| p.parse().ok()).filter(|p| *p < PAGES.len()).unwrap_or(0));
    ns_app.setDelegate(Some(ProtocolObject::from_ref(&*ctrl)));
    let _timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(0.5, target, sel!(tick:), None, true) };
    poller();
    window.center();
    ctrl.redraw();
    ctrl.show();
    if c.launch_on_open && orb::detect_orb().is_some() {
        work(&format!("Launching {}", c.desktop.name()), || setup_then(true));
    }
    let _keep = (status_item, ctrl);
    ns_app.run();
}
