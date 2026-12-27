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
    s.setHuggingPriority_forOrientation(490.0, NSLayoutConstraintOrientation::Vertical);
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

/// Put a stack at the top left of its page, as tall as what is in it: one with the page's height stretches any of its
/// views, a different one each time. (Hugging stays below 750, where texts would give way.)
fn pin_top(s: &NSStackView, page: &NSView, width: f64) {
    page.addSubview(s);
    s.setTranslatesAutoresizingMaskIntoConstraints(false);
    s.topAnchor().constraintEqualToAnchor(&page.topAnchor()).setActive(true);
    s.leadingAnchor().constraintEqualToAnchor(&page.leadingAnchor()).setActive(true);
    size(s, Some(width), None);
    s.setHuggingPriority_forOrientation(490.0, NSLayoutConstraintOrientation::Vertical);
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
pub(super) fn tile(mtm: MainThreadMarker, sym: &str, color: &NSColor, side: f64) -> Retained<NSView> {
    // a letter where there is no such symbol
    let iv: Retained<NSView> = match symbol(sym, side * 0.5) {
        Some(img) => {
            let iv = NSImageView::new(mtm);
            iv.setImage(Some(&img));
            iv.setContentTintColor(Some(&NSColor::whiteColor()));
            view(&iv)
        }
        None => view(&label(mtm, sym, side * 0.6, true, Some(NSColor::whiteColor()))),
    };
    // the square is a view of its own: an image view grows by the symbol's own margins
    let t = NSView::new(mtm);
    t.addSubview(&iv);
    iv.setTranslatesAutoresizingMaskIntoConstraints(false);
    iv.centerXAnchor().constraintEqualToAnchor(&t.centerXAnchor()).setActive(true);
    let up = if iv.downcast_ref::<NSTextField>().is_some() { -2.0 } else { 0.0 }; // small letters sit low
    iv.centerYAnchor().constraintEqualToAnchor_constant(&t.centerYAnchor(), up).setActive(true);
    size(&t, Some(side), Some(side));
    style(&t, color, side * 0.24, false);
    t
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

struct Builder<'a> {
    mtm: MainThreadMarker,
    target: &'a AnyObject,
    ui: Ui,
    /// above and below the texts of a row
    pad: f64,
    /// what a row with buttons has no text on: its icon, margins and buttons
    side: f64,
}

/// A page's views, top to bottom.
type Views = Vec<Retained<NSView>>;

impl Builder<'_> {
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

    /// Icon tile, title, subtitle, and a control on the right.
    fn row(&mut self, sym: &str, color: Retained<NSColor>, title: &str, sub: impl Into<Sub>, control: Option<Retained<NSView>>) -> Retained<NSView> {
        let mtm = self.mtm;
        let t = label(mtm, title, 14.0, false, None);
        let s = label(mtm, "", 12.0, false, Some(NSColor::secondaryLabelColor()));
        let narrow = control.as_ref().is_some_and(|c| c.downcast_ref::<NSSwitch>().is_none());
        s.setPreferredMaxLayoutWidth(CARD - if narrow { self.side } else { 165.0 });
        match sub.into() {
            Sub::Fixed(text) => s.setStringValue(&ns(&text)),
            Sub::Live(key) => self.ui.labels.push((key, s.clone())),
        }
        let texts = vstack(mtm, &[&t, &s], 2.0);
        texts.setHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
        let ic = tile(mtm, sym, &color, 32.0);
        let mut v: Vec<&NSView> = vec![&ic, &texts];
        if let Some(c) = &control {
            v.push(c);
        }
        let r = hstack(mtm, &v, 14.0);
        r.setEdgeInsets(NSEdgeInsets { top: self.pad, left: 16.0, bottom: self.pad, right: 16.0 });
        size(&r, Some(CARD), None);
        // a stack doesn't grow for its texts by itself: two lines would touch the separators
        r.heightAnchor().constraintGreaterThanOrEqualToAnchor_constant(&texts.heightAnchor(), 2.0 * self.pad).setActive(true);
        r.into_super()
    }

    fn switch_row(&mut self, sym: &str, color: Retained<NSColor>, title: &str, sub: impl Into<Sub>, tag: isize) -> Retained<NSView> {
        let s = self.switch(tag);
        self.row(sym, color, title, sub, Some(s))
    }

    fn button_row(&mut self, sym: &str, color: Retained<NSColor>, title: &str, sub: impl Into<Sub>, button: &str, tag: isize) -> Retained<NSView> {
        let b = self.button(button, tag);
        self.row(sym, color, title, sub, Some(view(&b)))
    }

    fn popup(&self) -> Retained<NSPopUpButton> {
        NSPopUpButton::initWithFrame_pullsDown(self.mtm.alloc(), NSRect::ZERO, false)
    }

    /// The card on top of Home: icon, state, the big button.
    fn hero(&mut self) -> Retained<NSView> {
        let mtm = self.mtm;
        let icon = NSImageView::new(mtm);
        show_logo(mtm, Some(&icon));
        self.ui.logo = Some(icon.clone());
        size(&icon, Some(150.0), Some(150.0));
        let title = label(mtm, "Gnomac", 34.0, true, None);
        let status = label(mtm, "", 15.0, false, Some(NSColor::secondaryLabelColor()));
        status.setPreferredMaxLayoutWidth(400.0);
        let detail = label(mtm, "", 12.5, false, Some(NSColor::tertiaryLabelColor()));
        detail.setPreferredMaxLayoutWidth(400.0);
        self.ui.labels.extend([(lbl::STATUS, status.clone()), (lbl::DETAIL, detail.clone())]);
        let launch = unsafe { NSButton::buttonWithTitle_target_action(&ns("Launch"), Some(self.target), Some(sel!(act:)), mtm) };
        launch.setTag(act::LAUNCH);
        launch.setKeyEquivalent(&ns("\r")); // default button: drawn in the accent color
        launch.setControlSize(NSControlSize::Large);
        launch.setImagePosition(NSCellImagePosition::ImageLeft);
        launch.setFont(Some(&NSFont::systemFontOfSize(15.0)));
        self.ui.launch = Some(launch.clone());
        let bar = NSProgressIndicator::new(mtm);
        bar.setIndeterminate(false);
        bar.setHidden(true);
        size(&bar, Some(220.0), None);
        self.ui.bar = Some(bar.clone());
        let texts = vstack(mtm, &[&title, &status, &detail, &hstack(mtm, &[&launch, &bar], 14.0)], 6.0);
        texts.setCustomSpacing_afterView(14.0, &detail);
        let hero = hstack(mtm, &[&icon, &texts], 26.0);
        hero.setEdgeInsets(NSEdgeInsets { top: 24.0, left: 24.0, bottom: 24.0, right: 24.0 });
        size(&hero, Some(CARD), None);
        style(&hero, &NSColor::colorWithWhite_alpha(0.5, 0.07), 14.0, true);
        hero.into_super()
    }

    fn home(&mut self) -> Views {
        let desktops = self.popup();
        provision::DESKTOPS.iter().for_each(|d| desktops.addItemWithTitle(&ns(d.listed())));
        unsafe {
            desktops.setTarget(Some(self.target));
            desktops.setAction(Some(sel!(act:)));
        }
        desktops.setTag(act::DESKTOP);
        self.ui.desktop = Some(desktops.clone());
        let quick = [
            self.switch_row(
                "arrow.up.left.and.arrow.down.right",
                NSColor::blackColor(),
                "Immersive Mode",
                "The desktop opens filling the screen. Takes effect the next time it opens.",
                pref("immersive"),
            ),
            self.switch_row("keyboard.fill", NSColor::systemIndigoColor(), "Mac Keyboard Layout", lbl::KEYBOARD, pref("keyboard_match")),
            self.switch_row("command", NSColor::systemOrangeColor(), "Cmd as Super in Full Screen", lbl::CMD, pref("cmd_capture")),
            self.row(
                "rectangle.stack.fill",
                NSColor::systemIndigoColor(),
                "Desktop",
                "Each has a machine of its own: switching keeps the other as it is.",
                Some(view(&desktops)),
            ),
            self.switch_row("circle.lefthalf.filled", NSColor::darkGrayColor(), "Dark Style", "The desktop and its apps use the dark style.", pref("dark")),
            self.button_row("cpu", NSColor::systemPinkColor(), "Resources", lbl::RESOURCES, "Configure…", act::RESOURCES),
        ];
        vec![self.hero(), section(self.mtm, "Quick Settings"), view(&card(self.mtm, &quick))]
    }

    /// A row whose button starts work that the row itself then shows: a spinner in place of the button, and the text.
    fn work_row(&mut self, sym: &str, color: Retained<NSColor>, title: &str, button: &str, tag: isize) -> Retained<NSView> {
        let control = self.work_button(button, tag);
        self.row(sym, color, title, tag, Some(control))
    }

    fn work_button(&mut self, button: &str, tag: isize) -> Retained<NSView> {
        let spinner = NSProgressIndicator::new(self.mtm);
        spinner.setStyle(NSProgressIndicatorStyle::Spinning);
        spinner.setControlSize(NSControlSize::Small);
        spinner.setHidden(true);
        self.ui.spinners.push((tag, spinner.clone()));
        let state = label(self.mtm, "", 12.0, false, Some(NSColor::secondaryLabelColor()));
        self.ui.labels.push((lbl::DONE + tag, state.clone()));
        view(&hstack(self.mtm, &[&spinner, &state, &self.button(button, tag)], 10.0))
    }

    /// The box that says whether an app is in Linux, with a word on how it stands below. Apps come and go by their boxes only.
    fn check(&mut self, id: &str, column: &str) -> Retained<NSView> {
        let (mtm, tag) = (self.mtm, extra_tag(id));
        let b = unsafe { NSButton::checkboxWithTitle_target_action(&ns(""), Some(self.target), Some(sel!(act:)), mtm) };
        b.setTag(tag);
        b.setAccessibilityLabel(Some(&ns(&format!("{}, {column}", provision::part_of(id).0))));
        let spinner = NSProgressIndicator::new(mtm);
        spinner.setStyle(NSProgressIndicatorStyle::Spinning);
        spinner.setControlSize(NSControlSize::Mini);
        spinner.setHidden(true);
        size(&spinner, Some(10.0), Some(10.0));
        self.ui.spinners.push((tag, spinner.clone()));
        let status = label(mtm, "", 11.0, false, None);
        self.ui.boxes.push((tag, b.clone(), status.clone()));
        let below = hstack(mtm, &[&spinner, &status], 4.0);
        size(&below, None, Some(14.0));
        let column = column_of(mtm, &[&b, &below]);
        size(&column, None, Some(16.0 + 3.0 + 14.0)); // a tall row doesn't pull it apart
        column
    }

    /// An app's row: what it is, and a box in each column.
    fn app_row(&mut self, sym: &str, color: Retained<NSColor>, id: &str, columns: &[Retained<NSView>]) -> Retained<NSView> {
        self.side = 94.0 + (COLUMN + 14.0) * columns.len() as f64;
        let columns: Vec<&NSView> = columns.iter().map(|c| &**c).collect();
        let control = hstack(self.mtm, &columns, 8.0);
        let control = view(&control);
        let row = self.row(sym, color, provision::part_of(id).0, extra_tag(id), Some(control));
        let text = &self.ui.labels.last().expect("the row's text").1;
        text.cell().expect("a label's cell").setTruncatesLastVisibleLine(true);
        self.side = 250.0;
        row
    }

    /// A coding agent, with its maker's desktop app, if there is one, as a choice of its own.
    fn agent_row(&mut self, id: &str, app: Option<&str>) -> Retained<NSView> {
        let (sym, color) = match id {
            "claude" => ("asterisk", NSColor::systemBrownColor()),
            "codex" => ("terminal.fill", NSColor::blackColor()),
            "opencode" => ("curlybraces", NSColor::systemGrayColor()),
            "omp" => ("π", NSColor::systemPinkColor()),
            _ => ("arrow.up", NSColor::systemIndigoColor()),
        };
        let app = match app {
            Some(app) => self.check(app, "Desktop App"),
            None => column_of(self.mtm, &[&label(self.mtm, "Not available", 11.0, false, Some(NSColor::tertiaryLabelColor()))]),
        };
        let columns = [self.check(id, "Terminal"), app];
        self.app_row(sym, color, id, &columns)
    }

    /// What stands above a card: the names of its columns, right above their boxes, and `title` on the left.
    fn heading(&self, title: &[&NSView], columns: &[&str]) -> Retained<NSView> {
        let left = hstack(self.mtm, title, 8.0);
        let grow = NSView::new(self.mtm);
        grow.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
        let columns: Vec<_> = columns.iter().map(|c| column_of(self.mtm, &[&label(self.mtm, c, 11.0, true, Some(NSColor::secondaryLabelColor()))])).collect();
        let columns = hstack(self.mtm, &columns.iter().map(|c| &**c).collect::<Vec<_>>(), 8.0);
        let h = hstack(self.mtm, &[&left, &grow, &columns], 0.0);
        h.setEdgeInsets(NSEdgeInsets { top: 0.0, left: 4.0, bottom: 0.0, right: 16.0 });
        size(&h, Some(CARD), None);
        h.into_super()
    }

    /// The line under a page's title: what the page is for.
    fn hint(&mut self, key: isize) -> Retained<NSView> {
        let l = label(self.mtm, "", 13.0, false, Some(NSColor::secondaryLabelColor()));
        l.setPreferredMaxLayoutWidth(CARD - 8.0);
        self.ui.labels.push((key, l.clone()));
        let s = hstack(self.mtm, &[&l], 0.0);
        s.setEdgeInsets(NSEdgeInsets { top: 0.0, left: 4.0, bottom: 0.0, right: 0.0 });
        size(&s, None, Some(18.0));
        s.into_super()
    }

    /// Apps to install in Linux, nothing else: what comes from the Mac is on Import.
    fn apps(&mut self) -> Views {
        self.pad = 8.0; // two cards on one page
        let hint = label(self.mtm, "", 13.0, false, Some(NSColor::secondaryLabelColor()));
        hint.setPreferredMaxLayoutWidth(CARD - 240.0);
        hint.setMaximumNumberOfLines(2);
        hint.cell().expect("a label's cell").setTruncatesLastVisibleLine(true);
        hint.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
        self.ui.labels.push((lbl::APPS, hint.clone()));
        let (undo, button) = (self.button("Undo", act::UNDO), self.button("Install", act::INSTALL));
        button.setBezelColor(Some(&NSColor::controlAccentColor()));
        let top = hstack(self.mtm, &[&hint, &undo, &button], 10.0);
        top.setEdgeInsets(NSEdgeInsets { top: 0.0, left: 4.0, bottom: 0.0, right: 0.0 });
        size(&top, Some(CARD), None);
        let rows: Vec<_> = EXTRAS
            .iter()
            .take_while(|e| e.0 != AGENTS[0].0)
            .map(|(id, _)| {
                let (sym, color) = match *id {
                    "chrome" => ("globe", NSColor::systemOrangeColor()),
                    "telegram" => ("paperplane.fill", NSColor::systemBlueColor()),
                    "whatsapp" => ("message.fill", NSColor::systemGreenColor()),
                    _ => ("chevron.left.forwardslash.chevron.right", NSColor::systemPurpleColor()),
                };
                let column = self.check(id, "In Linux");
                self.app_row(sym, color, id, &[column])
            })
            .collect();
        let more = "Thousands more are in Linux's own app store: Software in GNOME, Discover in KDE Plasma.";
        let agents: Vec<_> = AGENTS.iter().map(|(id, app)| self.agent_row(id, *app)).collect();
        self.pad = 12.0;
        let title = label(self.mtm, "Coding Agents", 14.0, true, None);
        let about = label(self.mtm, "", 12.0, false, Some(NSColor::secondaryLabelColor()));
        self.ui.labels.push((lbl::AGENTS, about.clone()));
        let apps = vstack(self.mtm, &[&self.heading(&[], &["In Linux"]), &card(self.mtm, &rows)], 4.0);
        let agents = vstack(self.mtm, &[&self.heading(&[&title, &about], &["Terminal", "Desktop App"]), &card(self.mtm, &agents)], 6.0);
        vec![view(&top), view(&apps), view(&agents), note(self.mtm, more)]
    }

    /// What can come from the Mac into Linux.
    fn import(&mut self) -> Views {
        let hint = self.hint(lbl::IMPORT);
        let rows = [
            self.work_row("globe", NSColor::systemOrangeColor(), "Chrome Profile", "Import…", act::CHROME_IMPORT),
            self.work_row("chevron.left.forwardslash.chevron.right", NSColor::systemPurpleColor(), "T3 Code Settings", "Import…", act::T3_IMPORT),
            self.work_row("key.horizontal.fill", NSColor::systemGrayColor(), "SSH Keys and Hosts", "Link", act::SSH_IMPORT),
            self.work_row("terminal.fill", NSColor::blackColor(), "GitHub Sign-In", "Import…", act::GH_IMPORT),
        ];
        vec![hint, view(&card(self.mtm, &rows))]
    }

    fn permissions(&mut self) -> Views {
        let rows = [
            self.switch_row("camera.fill", NSColor::systemGreenColor(), "Mac Camera", lbl::CAMERA, act::CAMERA),
            self.switch_row("mic.fill", NSColor::systemRedColor(), "Mac Microphone", lbl::MIC, act::MIC),
            self.switch_row("person.badge.key.fill", NSColor::systemBlueColor(), "Phone Passkeys", lbl::PASSKEY, act::PASSKEY),
            self.row("network", NSColor::systemBlueColor(), "Local Network", lbl::LAN, None),
            self.row("speaker.wave.2.fill", NSColor::systemPinkColor(), "Sound", "Plays through the Mac's speakers out of the box.", None),
            self.row(
                "lock.open.fill",
                NSColor::systemGrayColor(),
                "No Linux Passwords",
                "Your Mac account is the security boundary: installing software or changing settings in Linux never asks for a password.",
                None,
            ),
        ];
        vec![view(&card(self.mtm, &rows))]
    }

    fn sharing(&mut self) -> Views {
        let home = format!("{} has the same path inside Linux, and is \"Mac Home\" in Files.", app::mac_home());
        let rows = [
            self.switch_row("doc.on.clipboard", NSColor::systemIndigoColor(), "Share Clipboard", lbl::CLIPBOARD, pref("clipboard")),
            self.row("house.fill", NSColor::systemTealColor(), "Mac Home in Linux", home.as_str(), None),
            self.button_row("externaldrive.fill", NSColor::systemBlueColor(), "Linux Files on the Mac", lbl::LINUX_FILES, "Show in Finder", act::FINDER),
        ];
        vec![view(&card(self.mtm, &rows))]
    }

    fn network(&mut self) -> Views {
        let rows = [
            self.row("globe", NSColor::systemBlueColor(), "Hostname", lbl::HOST, None),
            self.row("point.3.connected.trianglepath.dotted", NSColor::systemIndigoColor(), "Address", lbl::IP, None),
            self.row(
                "wifi",
                NSColor::systemGreenColor(),
                "Online for Apps",
                "Linux uses the Mac's connection; apps always see it as online (NetworkManager is off).",
                None,
            ),
        ];
        vec![view(&card(self.mtm, &rows))]
    }

    fn machine(&mut self) -> Views {
        let mtm = self.mtm;
        let snapshots = self.popup();
        size(&snapshots, Some(210.0), None);
        self.ui.snapshots = Some(snapshots.clone());
        let snap = hstack(mtm, &[&snapshots, &self.button("Restore…", act::RESTORE), &self.button("Take", act::SNAPSHOT)], 6.0);
        let run = hstack(mtm, &[&self.button("Close", act::CLOSE), &self.button("Start", act::START_STOP)], 6.0);
        let rows = [
            self.row("cpu.fill", NSColor::systemPurpleColor(), "State", lbl::MACHINE, Some(view(&run))),
            self.button_row("slider.horizontal.3", NSColor::systemPinkColor(), "Resources", lbl::RESOURCES, "Configure…", act::RESOURCES),
            self.row("clock.arrow.circlepath", NSColor::systemOrangeColor(), "Snapshots", lbl::SNAPSHOTS, Some(view(&snap))),
            self.button_row(
                "archivebox.fill",
                NSColor::systemBrownColor(),
                "Backup",
                "A full copy of the machine to ~/gnomac backups (OrbStack can import it).",
                "Export…",
                act::EXPORT,
            ),
            self.button_row("wrench.and.screwdriver.fill", NSColor::systemGrayColor(), "Setup", lbl::SETUP, "Repair", act::REPAIR),
            self.button_row(
                "trash.fill",
                NSColor::systemRedColor(),
                "Delete Machine",
                "Removes Linux and everything in it. Your Mac files stay.",
                "Delete…",
                act::DELETE,
            ),
        ];
        vec![view(&card(mtm, &rows))]
    }

    fn startup(&mut self) -> Views {
        let rows = [
            self.switch_row(
                "person.crop.circle.fill",
                NSColor::systemBlueColor(),
                "Open Gnomac at Login",
                "Gnomac starts with your Mac (menu bar item and window).",
                act::LOGIN,
            ),
            self.switch_row(
                "play.circle.fill",
                NSColor::systemGreenColor(),
                "Launch the Desktop When Gnomac Opens",
                "Skip the Launch click.",
                pref("launch_on_open"),
            ),
            self.switch_row(
                "arrow.down.circle.fill",
                NSColor::systemTealColor(),
                "Check for New Versions",
                "Once a day Gnomac asks GitHub (api.github.com) for its latest release. Nothing about you or your Mac is sent.",
                pref("update_check"),
            ),
            self.button_row("shippingbox.fill", NSColor::systemIndigoColor(), "Version", lbl::NEW_VERSION, "Download", act::DOWNLOAD),
            self.switch_row(
                "power",
                NSColor::systemGrayColor(),
                "Desktop Starts with the Machine",
                "It comes back by itself after OrbStack or the Mac restarts.",
                pref("autostart"),
            ),
        ];
        vec![view(&card(self.mtm, &rows))]
    }

    /// The pages, one shown at a time, below their title.
    fn content(&mut self) -> Retained<NSView> {
        let mtm = self.mtm;
        let content = NSView::new(mtm);
        content.setFrame(NSRect::new(NSPoint::new(SIDEBAR, 0.0), NSSize::new(W - SIDEBAR, H)));
        // in the order of PAGES
        for page in [self.home(), self.apps(), self.import(), self.permissions(), self.sharing(), self.network(), self.machine(), self.startup()] {
            let p = NSStackView::new(mtm);
            p.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
            p.setAlignment(NSLayoutAttribute::Leading);
            p.setSpacing(14.0);
            p.setEdgeInsets(NSEdgeInsets { top: 90.0, left: 40.0, bottom: 20.0, right: 40.0 });
            page.iter().for_each(|v| p.addView_inGravity(v, NSStackViewGravity::Top));
            pin_top(&p, &content, W - SIDEBAR);
            self.ui.pages.push(p);
        }
        let title = label(mtm, PAGES[0].0, 20.0, true, None);
        self.ui.page_title = Some(title.clone());
        let holder = hstack(mtm, &[&title], 0.0);
        holder.setFrame(NSRect::new(NSPoint::new(44.0, H - 70.0), NSSize::new(400.0, 40.0)));
        content.addSubview(&holder);
        content
    }

    fn sidebar(&mut self) -> Retained<NSVisualEffectView> {
        let mtm = self.mtm;
        let sidebar = NSVisualEffectView::new(mtm);
        sidebar.setMaterial(NSVisualEffectMaterial::Sidebar);
        sidebar.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        sidebar.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(SIDEBAR, H)));
        let side = NSStackView::new(mtm);
        side.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        side.setAlignment(NSLayoutAttribute::Leading);
        side.setSpacing(6.0);
        side.setEdgeInsets(NSEdgeInsets { top: 60.0, left: 16.0, bottom: 20.0, right: 16.0 });
        for (i, (name, sym, color)) in PAGES.iter().enumerate() {
            let t = tile(mtm, sym, &color(), 26.0);
            let l = label(mtm, name, 14.0, false, None);
            let item = hstack(mtm, &[&t, &l], 10.0);
            item.setEdgeInsets(NSEdgeInsets { top: 5.0, left: 8.0, bottom: 5.0, right: 8.0 });
            size(&item, Some(SIDEBAR - 32.0), None);
            let g = unsafe { NSClickGestureRecognizer::initWithTarget_action(mtm.alloc(), Some(self.target), Some(sel!(page:))) };
            item.addGestureRecognizer(&g);
            side.addView_inGravity(&item, NSStackViewGravity::Top);
            if i == 0 {
                side.setCustomSpacing_afterView(16.0, &item); // Home stands apart, as in Settings apps
            }
            self.ui.sidebar.push((item, l));
        }
        let version = label(mtm, &format!("Version {}", env!("CARGO_PKG_VERSION")), 12.0, false, Some(NSColor::secondaryLabelColor()));
        let log = self.button("Show Log…", act::LOG);
        log.setBordered(false);
        log.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        let footer = vstack(mtm, &[&version, &log], 2.0);
        // a place of its own: as the stack's bottom view it sometimes ended up right under the pages
        footer.setFrame(NSRect::new(NSPoint::new(28.0, 20.0), NSSize::new(SIDEBAR - 40.0, 40.0)));
        pin_top(&side, &sidebar, SIDEBAR);
        sidebar.addSubview(&footer);
        sidebar
    }

    /// The menu-bar item. It lives as long as the returned value.
    fn menu_bar(&mut self) -> Retained<NSStatusItem> {
        let mtm = self.mtm;
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        let mut item = |title: &str, tag: isize, key: &str| {
            let it = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(title), Some(sel!(menuAct:)), &ns(key)) };
            unsafe { it.setTarget(Some(self.target)) };
            it.setTag(tag);
            self.ui.menu.push((tag, it.clone()));
            menu.addItem(&it);
            it
        };
        item("Launch", act::LAUNCH, "");
        let fs = item("Full Screen", act::FULLSCREEN, "f");
        fs.setKeyEquivalentModifierMask(NSEventModifierFlags::Control | NSEventModifierFlags::Option | NSEventModifierFlags::Command);
        hotkey::register(self.target.retain(), fs);
        item("Close", act::CLOSE, "");
        item("Update System", act::UPDATE, "");
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        item("Mac Camera in Linux", act::CAMERA, "");
        item("Mac Microphone in Linux", act::MIC, "");
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        item("Show Gnomac", act::SHOW_WINDOW, "");
        menu.addItem(&menu_item(mtm, "Quit Gnomac", sel!(terminate:), "q"));
        let status = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if let Some(b) = status.button(mtm) {
            match symbol("macwindow.on.rectangle", 14.0) {
                Some(img) => {
                    img.setTemplate(true);
                    b.setImage(Some(&img));
                }
                None => b.setTitle(&ns("Gnomac")),
            }
        }
        status.setMenu(Some(&menu));
        status
    }
}

/// A row's subtitle: fixed text, or a label redrawn from the status (one of `lbl`).
enum Sub {
    Fixed(String),
    Live(isize),
}
impl From<&str> for Sub {
    fn from(s: &str) -> Self {
        Sub::Fixed(s.into())
    }
}
impl From<isize> for Sub {
    fn from(key: isize) -> Self {
        Sub::Live(key)
    }
}

fn section(mtm: MainThreadMarker, title: &str) -> Retained<NSView> {
    let l = label(mtm, title, 15.0, true, None);
    let s = hstack(mtm, &[&l], 0.0);
    s.setEdgeInsets(NSEdgeInsets { top: 14.0, left: 4.0, bottom: 0.0, right: 0.0 });
    s.into_super()
}

/// Small print under a card.
fn note(mtm: MainThreadMarker, text: &str) -> Retained<NSView> {
    let l = label(mtm, text, 12.0, false, Some(NSColor::secondaryLabelColor()));
    l.setPreferredMaxLayoutWidth(CARD - 32.0);
    let s = hstack(mtm, &[&l], 0.0);
    s.setEdgeInsets(NSEdgeInsets { top: 0.0, left: 16.0, bottom: 0.0, right: 16.0 });
    s.into_super()
}

/// The button of this extra.
/// The width of the Apps page's columns
const COLUMN: f64 = 86.0;

/// One place in such a column, its views centered below each other.
fn column_of(mtm: MainThreadMarker, views: &[&NSView]) -> Retained<NSView> {
    let s = vstack(mtm, views, 3.0);
    s.setAlignment(NSLayoutAttribute::CenterX);
    size(&s, Some(COLUMN), None);
    s.into_super()
}

fn extra_tag(id: &str) -> isize {
    act::EXTRA + EXTRAS.iter().position(|e| e.0 == id).expect("an extra") as isize
}

fn view<T: AsRef<NSView>>(v: &T) -> Retained<NSView> {
    v.as_ref().retain()
}

fn menu_item(mtm: MainThreadMarker, title: &str, action: objc2::runtime::Sel, key: &str) -> Retained<NSMenuItem> {
    unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(title), Some(action), &ns(key)) }
}

/// The app's own menu: Close Window (⌘W), Quit (⌘Q).
fn main_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let (main, item, menu) = (NSMenu::new(mtm), NSMenuItem::new(mtm), NSMenu::new(mtm));
    menu.addItem(&menu_item(mtm, "Close Window", sel!(performClose:), "w"));
    menu.addItem(&menu_item(mtm, "Quit Gnomac", sel!(terminate:), "q"));
    item.setSubmenu(Some(&menu));
    main.addItem(&item);
    main
}

fn window(mtm: MainThreadMarker) -> Retained<NSWindow> {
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
    window
}

/// GNOMAC_PAGE=n opens on page n (docs screenshots)
fn first_page() -> usize {
    std::env::var("GNOMAC_PAGE").ok().and_then(|p| p.parse().ok()).filter(|p| *p < PAGES.len()).unwrap_or(0)
}

/// A picture of the page in a file. `clicks` (GNOMAC_CLICK, for tests) come first, comma-separated: an app's id clicks its box,
/// "install" the button, "undo" the one beside it; "yes" or "no" is the answer to questions from then on, which are printed
/// (without one: no); "setup" runs setup; "say" prints the Apps page as text; "wait" waits for the work to end; a number waits that many
/// seconds; "file.png" takes a picture in between.
fn picture(ctrl: &Controller, root: &NSView, file: &str, clicks: &str) {
    *ANSWER.lock().unwrap() = Some(false);
    VISIBLE.store(true, Ordering::SeqCst);
    ctrl.show_page(first_page());
    for step in clicks.split(',').filter(|s| !s.is_empty()).chain([file]) {
        if !is_busy() {
            let st = app::status(&cfg(), true);
            shared(|s| {
                s.status = Some(st);
                s.settle();
            });
        }
        ctrl.redraw();
        match step {
            "say" => ctrl.say(),
            "wait" => {
                while is_busy() {
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
            "install" => ctrl.click(act::INSTALL),
            "undo" => ctrl.click(act::UNDO),
            "yes" | "no" => *ANSWER.lock().unwrap() = Some(step == "yes"),
            "setup" => ctrl.handle(act::REPAIR), // as the first launch does it, without opening the desktop
            id if EXTRAS.iter().any(|e| e.0 == id) => ctrl.click(extra_tag(id)),
            n if n.parse::<u64>().is_ok() => std::thread::sleep(Duration::from_secs(n.parse().unwrap())),
            file => {
                root.layoutSubtreeIfNeeded();
                let png = root.bitmapImageRepForCachingDisplayInRect(root.bounds()).and_then(|rep| {
                    root.cacheDisplayInRect_toBitmapImageRep(root.bounds(), &rep);
                    unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }
                });
                if let Err(e) = std::fs::write(file, png.expect("a picture").to_vec()) {
                    eprintln!("{file}: {e}");
                }
            }
        }
    }
}

pub fn run() {
    let mtm = MainThreadMarker::new().expect("main thread");
    let ns_app = NSApplication::sharedApplication(mtm);
    // GNOMAC_PICTURE=file.png: a picture of the page GNOMAC_PAGE, without a window or anything else on the screen
    let file = std::env::var("GNOMAC_PICTURE").ok();
    if file.is_none() && std::env::var_os("GNOMAC_CLICK").is_some() {
        eprintln!("GNOMAC_CLICK needs GNOMAC_PICTURE: no window is opened for a test");
        std::process::exit(2);
    }
    ns_app.setActivationPolicy(if file.is_some() { NSApplicationActivationPolicy::Prohibited } else { NSApplicationActivationPolicy::Regular });
    if file.is_some() && std::env::var_os("GNOMAC_DARK").is_some() {
        ns_app.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref());
    }
    let window = window(mtm);
    let ctrl = mtm.alloc::<Controller>().set_ivars(RefCell::new(Ui::default()));
    let ctrl: Retained<Controller> = unsafe { msg_send![super(ctrl), init] };
    let target: &AnyObject = ctrl.as_ref();

    let mut b = Builder { mtm, target, ui: Ui::default(), pad: 12.0, side: 250.0 };
    let root = NSView::new(mtm);
    root.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(W, H)));
    root.addSubview(&b.sidebar());
    root.addSubview(&b.content());
    window.setContentView(Some(&root));
    b.ui.window = Some(window.clone());
    if let Some(file) = file {
        style(&root, &NSColor::windowBackgroundColor(), 0.0, false); // the window's own is not in the picture
        *ctrl.ivars().borrow_mut() = b.ui;
        return picture(&ctrl, &root, &file, &std::env::var("GNOMAC_CLICK").unwrap_or_default());
    }
    let status_item = b.menu_bar();
    ns_app.setMainMenu(Some(&main_menu(mtm)));

    *ctrl.ivars().borrow_mut() = b.ui;
    ctrl.show_page(first_page());
    ns_app.setDelegate(Some(ProtocolObject::from_ref(&*ctrl)));
    let timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(0.5, target, sel!(tick:), None, true) };
    unsafe { NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSModalPanelRunLoopMode) }; // alerts don't stop it
    let events = NSWorkspace::sharedWorkspace().notificationCenter();
    unsafe {
        events.addObserver_selector_name_object(target, sel!(activated:), Some(NSWorkspaceDidActivateApplicationNotification), None);
        let center = NSNotificationCenter::defaultCenter();
        center.addObserver_selector_name_object(target, sel!(uncovered:), Some(NSWindowDidChangeOcclusionStateNotification), Some(&window));
    }
    crate::clip::WAKE.get_or_init(|| clip_arrived);
    poller();
    window.center();
    ctrl.redraw();
    ctrl.show();
    let c = cfg();
    if c.launch_on_open && orb::detect_orb().is_some() {
        work(&format!("Launching {}", c.desktop.name()), launch);
    }
    let _keep = (status_item, ctrl);
    ns_app.run();
}
