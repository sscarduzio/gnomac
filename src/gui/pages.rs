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

pub(super) struct Builder<'a> {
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

impl<'a> Builder<'a> {
    pub(super) fn new(mtm: MainThreadMarker, target: &'a AnyObject) -> Self {
        Builder { mtm, target, ui: Ui::default(), pad: 12.0, side: 250.0 }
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

    /// All of `v` is a button, which nobody sees: VoiceOver and the keyboard can press it too.
    fn over(&self, v: &NSView, name: &str, action: objc2::runtime::Sel, tag: isize) {
        let b = unsafe { NSButton::buttonWithTitle_target_action(&ns(""), Some(self.target), Some(action), self.mtm) };
        b.setTransparent(true);
        b.setTag(tag);
        b.setAccessibilityLabel(Some(&ns(name)));
        b.setTranslatesAutoresizingMaskIntoConstraints(false);
        v.addSubview(&b);
        b.leadingAnchor().constraintEqualToAnchor(&v.leadingAnchor()).setActive(true);
        b.trailingAnchor().constraintEqualToAnchor(&v.trailingAnchor()).setActive(true);
        b.topAnchor().constraintEqualToAnchor(&v.topAnchor()).setActive(true);
        b.bottomAnchor().constraintEqualToAnchor(&v.bottomAnchor()).setActive(true);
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
            if !narrow {
                c.setAccessibilityLabel(Some(&ns(title))); // a switch has no text of its own
            }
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
        let title = label(mtm, "", 30.0, true, None);
        one_line(&title);
        size(&title, Some(400.0), None);
        let status = label(mtm, "", 15.0, false, Some(NSColor::secondaryLabelColor()));
        status.setPreferredMaxLayoutWidth(400.0);
        let detail = label(mtm, "", 12.5, false, Some(NSColor::tertiaryLabelColor()));
        detail.setPreferredMaxLayoutWidth(400.0);
        self.ui.labels.extend([(lbl::NAME, title.clone()), (lbl::STATUS, status.clone()), (lbl::DETAIL, detail.clone())]);
        let launch = unsafe { NSButton::buttonWithTitle_target_action(&ns("Open"), Some(self.target), Some(sel!(act:)), mtm) };
        launch.setTag(act::LAUNCH);
        launch.setKeyEquivalent(&ns("\r")); // default button: drawn in the accent color
        launch.setControlSize(NSControlSize::Large);
        launch.setImagePosition(NSCellImagePosition::ImageLeft);
        launch.setFont(Some(&NSFont::systemFontOfSize(15.0)));
        self.ui.launch = Some(launch.clone());
        let bar = NSProgressIndicator::new(mtm);
        bar.setIndeterminate(false);
        bar.setHidden(true);
        size(&bar, Some(130.0), None); // beside the longest button and Cancel
        self.ui.bar = Some(bar.clone());
        let cancel = self.button("Cancel", act::CANCEL);
        let texts = vstack(mtm, &[&title, &status, &detail, &hstack(mtm, &[&launch, &bar, &cancel], 14.0)], 6.0);
        texts.setCustomSpacing_afterView(14.0, &detail);
        let hero = hstack(mtm, &[&icon, &texts], 26.0);
        hero.setEdgeInsets(NSEdgeInsets { top: 24.0, left: 24.0, bottom: 24.0, right: 24.0 });
        size(&hero, Some(CARD), None);
        style(&hero, &NSColor::colorWithWhite_alpha(0.5, 0.07), 14.0, true);
        hero.into_super()
    }

    fn home(&mut self) -> Views {
        let quick = [
            self.switch_row(
                "arrow.up.left.and.arrow.down.right",
                NSColor::blackColor(),
                "Immersive Mode",
                "The desktop opens filling the screen. Takes effect the next time it opens.",
                pref("immersive"),
            ),
            self.switch_row("keyboard.fill", NSColor::systemIndigoColor(), "Mac Keyboard Layout", lbl::KEYBOARD, pref("keyboard_match")),
            self.switch_row("circle.lefthalf.filled", NSColor::darkGrayColor(), "Dark Style", lbl::DARK, pref("dark")),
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
            self.work_row("key.horizontal.fill", NSColor::systemGrayColor(), "SSH Keys and Hosts", "Import", act::SSH_IMPORT),
            self.work_row("terminal.fill", NSColor::blackColor(), "GitHub Sign-In", "Import…", act::GH_IMPORT),
        ];
        vec![hint, view(&card(self.mtm, &rows))]
    }

    fn permissions(&mut self) -> Views {
        let rows = [
            self.switch_row("camera.fill", NSColor::systemGreenColor(), "Mac Camera", text::MEDIA[0], pref("camera")),
            self.switch_row("mic.fill", NSColor::systemRedColor(), "Mac Microphone", text::MEDIA[1], pref("mic")),
            self.switch_row("command", NSColor::systemOrangeColor(), "Mac Shortcuts Go to Linux in Full Screen", lbl::SHORTCUTS, pref("cmd_capture")),
            self.switch_row("option", NSColor::systemIndigoColor(), "Option as the Super Key", text::OPTION, pref("option_super")),
            self.switch_row("person.badge.key.fill", NSColor::systemBlueColor(), "Phone Passkeys", lbl::PASSKEY, act::PASSKEY),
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
        let clip = "What you copy on one side pastes on the other. Takes effect the next time the desktop opens.";
        let folder = format!(
            "{} is one folder for the Mac and all machines, at the same path in Linux. Linux sees no other files of this Mac.",
            app::shared_dir().display()
        );
        let rows = [
            self.switch_row("doc.on.clipboard", NSColor::systemIndigoColor(), "Share Clipboard", clip, pref("clipboard")),
            self.button_row("folder.fill", NSColor::systemBlueColor(), "Shared Folder", folder.as_str(), "Show in Finder", act::FINDER),
        ];
        vec![view(&card(self.mtm, &rows))]
    }

    fn network(&mut self) -> Views {
        let rows = [
            self.row("wifi", NSColor::systemGreenColor(), "Internet", "Linux uses the Mac's connection. There is nothing to set up.", None),
            self.row(
                "globe",
                NSColor::systemBlueColor(),
                "Linux Servers on the Mac",
                "A server on port 3000 in Linux is http://localhost:3000 on this Mac. Other devices can't reach it. If two machines use the same port, the first one has it.",
                None,
            ),
        ];
        vec![view(&card(self.mtm, &rows))]
    }

    fn machine(&mut self) -> Views {
        let mtm = self.mtm;
        let snapshots = self.popup();
        snapshots.setAccessibilityLabel(Some(&ns("Snapshot")));
        size(&snapshots, Some(210.0), None);
        self.ui.snapshots = Some(snapshots.clone());
        let snap = hstack(mtm, &[&snapshots, &self.button("Restore…", act::RESTORE), &self.button("Take", act::SNAPSHOT)], 6.0);
        let stop = self.button("Shut Down", act::CLOSE);
        let rows = [
            self.button_row("textformat", NSColor::systemBlueColor(), "Name", lbl::FOLDER, "Rename…", act::RENAME),
            self.row("cpu.fill", NSColor::systemPurpleColor(), "State", lbl::MACHINE, Some(view(&stop))),
            self.button_row("slider.horizontal.3", NSColor::systemPinkColor(), "Resources", lbl::RESOURCES, "Configure…", act::RESOURCES),
            self.row("clock.arrow.circlepath", NSColor::systemOrangeColor(), "Snapshots", lbl::SNAPSHOTS, Some(view(&snap))),
            self.button_row("wrench.and.screwdriver.fill", NSColor::systemGrayColor(), "Setup", lbl::SETUP, "Repair", act::REPAIR),
            self.button_row("trash.fill", NSColor::systemRedColor(), "Delete Machine", lbl::DELETE, "Delete…", act::DELETE),
        ];
        vec![view(&card(mtm, &rows))]
    }

    /// The outer level's first page: all machines (`machines`), and what else there is to say.
    fn list(&mut self) -> Views {
        let list = vstack(self.mtm, &[], 14.0);
        self.ui.list = Some(list.clone());
        let l = label(self.mtm, "", 12.0, false, Some(NSColor::secondaryLabelColor()));
        l.setPreferredMaxLayoutWidth(CARD - 32.0);
        self.ui.list_note = Some(l.clone());
        let s = hstack(self.mtm, &[&l], 0.0);
        s.setEdgeInsets(NSEdgeInsets { top: 0.0, left: 16.0, bottom: 0.0, right: 16.0 });
        vec![view(&list), s.into_super()]
    }

    /// The list, or without any machine the start of it all.
    pub(super) fn machines(&mut self, all: Vec<Shows>, none: bool) -> (Views, Vec<Row>) {
        let mtm = self.mtm;
        if none {
            return (vec![self.first_start()], vec![]);
        }
        let hint = label(mtm, "Each is a Linux of its own, with its own apps, files and settings.", 13.0, false, Some(NSColor::secondaryLabelColor()));
        hint.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
        let new = self.button("New…", act::NEW);
        new.setImage(symbol("plus", 11.0).as_deref());
        new.setImagePosition(NSCellImagePosition::ImageLeft);
        let top = hstack(mtm, &[&hint, &new], 10.0);
        top.setEdgeInsets(NSEdgeInsets { top: 0.0, left: 4.0, bottom: 0.0, right: 0.0 });
        size(&top, Some(CARD), None);
        let (rows, views): (Vec<_>, Vec<_>) = all.into_iter().enumerate().map(|(i, m)| self.machine_row(i, m)).unzip();
        let all = card(mtm, &views);
        // more than fit in the window are scrolled
        let height = all.fittingSize().height;
        let room = H - 90.0 - 30.0 - 14.0 - 60.0;
        (vec![view(&top), if height > room { scrolled(mtm, &all, height, room) } else { view(&all) }], rows)
    }

    fn first_start(&mut self) -> Retained<NSView> {
        let mtm = self.mtm;
        let icon = NSImageView::new(mtm);
        show_logo(mtm, Some(&icon));
        size(&icon, Some(170.0), Some(170.0));
        let title = label(mtm, "Gnomac", 34.0, true, None);
        let text = label(
            mtm,
            "A full Linux desktop in a window on your Mac. Pick one, and Gnomac downloads and sets it up. Your Mac's own files and settings aren't touched.",
            14.0,
            false,
            Some(NSColor::secondaryLabelColor()),
        );
        text.setAlignment(NSTextAlignment::Center);
        text.setPreferredMaxLayoutWidth(420.0);
        let go = self.button("Set Up Linux…", act::NEW);
        go.setKeyEquivalent(&ns("\r"));
        go.setControlSize(NSControlSize::Large);
        go.setFont(Some(&NSFont::systemFontOfSize(15.0)));
        let s = vstack(mtm, &[&icon, &title, &text, &go], 8.0);
        s.setAlignment(NSLayoutAttribute::CenterX);
        s.setCustomSpacing_afterView(20.0, &text);
        s.setEdgeInsets(NSEdgeInsets { top: 36.0, left: 24.0, bottom: 40.0, right: 24.0 });
        size(&s, Some(CARD), None);
        style(&s, &NSColor::colorWithWhite_alpha(0.5, 0.07), 14.0, true);
        s.into_super()
    }

    fn machine_row(&mut self, i: usize, m: Shows) -> (Row, Retained<NSView>) {
        let mtm = self.mtm;
        let tag = |what: isize| act::ROW + 10 * i as isize + act::IN_ROW.iter().position(|a| *a == what).expect("in a row") as isize;
        let (letter, color) = match m.desktop {
            provision::Desktop::Kde => ("K", NSColor::systemBlueColor()),
            provision::Desktop::Gnome => ("G", NSColor::systemPurpleColor()),
            provision::Desktop::Omarchy => ("O", NSColor::systemGreenColor()),
        };
        let icon = tile(mtm, letter, &color, 36.0);
        let name = label(mtm, &m.name, 14.0, true, None);
        one_line(&name);
        let dot = NSView::new(mtm);
        size(&dot, Some(8.0), Some(8.0));
        let (color, state) = match m.dot {
            text::Dot::Running => (NSColor::systemGreenColor(), "running"),
            text::Dot::Off => (NSColor::tertiaryLabelColor(), "off"),
            text::Dot::Busy => (NSColor::systemBlueColor(), "busy"),
            text::Dot::Unfinished => (NSColor::systemOrangeColor(), "not finished"),
            text::Dot::Problem => (NSColor::systemRedColor(), "problem"),
        };
        style(&dot, &color, 4.0, false);
        dot.setAccessibilityLabel(Some(&ns(state)));
        let text = label(mtm, "", 12.0, false, Some(NSColor::secondaryLabelColor()));
        text.setMaximumNumberOfLines(2);
        text.cell().expect("a label's cell").setTruncatesLastVisibleLine(true);
        let below = hstack(mtm, &[&dot, &text], 6.0);
        let bar = m.bar.then(|| {
            let bar = NSProgressIndicator::new(mtm);
            bar.setIndeterminate(false);
            bar.setControlSize(NSControlSize::Small);
            bar
        });
        let mut views: Vec<&NSView> = vec![&name, &below];
        views.extend(bar.iter().map(|b| &***b as &NSView));
        let texts = vstack(mtm, &views, 3.0);
        let open = self.button(m.button.0, tag(m.button.1));
        open.setEnabled(m.button.2);
        let settings = self.button("Settings", tag(act::ENTER));
        let more = self.more(&m, &tag);
        more.setHidden(m.bar); // nothing in it can be done during a setup
        let buttons = hstack(mtm, &[&open, &settings, &more], 6.0);
        // the texts get what the buttons leave
        let wide = CARD - 16.0 - 36.0 - 14.0 - 14.0 - buttons.fittingSize().width - 16.0;
        size(&texts, Some(wide), None);
        size(&name, Some(wide), None);
        text.setPreferredMaxLayoutWidth(wide - 14.0);
        bar.iter().for_each(|b| size(b, Some(wide), None));
        // a click beside the buttons goes in; not on the whole row, where it would take theirs
        let into = hstack(mtm, &[&icon, &texts], 14.0);
        self.over(&into, &m.name, sel!(act:), tag(act::ENTER));
        let r = hstack(mtm, &[&into, &buttons], 14.0);
        r.setEdgeInsets(NSEdgeInsets { top: 12.0, left: 16.0, bottom: 12.0, right: 16.0 });
        size(&r, Some(CARD), None);
        r.heightAnchor().constraintGreaterThanOrEqualToAnchor_constant(&texts.heightAnchor(), 24.0).setActive(true);
        (Row { shows: m, text, bar }, r.into_super())
    }

    /// The "…" at the end of a machine's row.
    fn more(&self, m: &Shows, tag: &dyn Fn(isize) -> isize) -> Retained<NSPopUpButton> {
        let p = NSPopUpButton::initWithFrame_pullsDown(self.mtm.alloc(), NSRect::ZERO, true);
        p.setAutoenablesItems(false);
        p.addItemWithTitle(&ns("")); // what the button itself shows
        if let Some(it) = p.itemAtIndex(0) {
            it.setImage(symbol("ellipsis", 12.0).as_deref());
        }
        if let Some(c) = p.cell().and_then(|c| c.downcast::<NSPopUpButtonCell>().ok()) {
            c.setArrowPosition(NSPopUpArrowPosition::NoArrow);
        }
        p.setAccessibilityLabel(Some(&ns(&format!("More for {}", m.name))));
        for (title, what, on) in
            [("Rename…", act::RENAME, m.dot != text::Dot::Problem), ("Shut Down", act::CLOSE, m.can[0]), ("Delete…", act::DELETE, m.can[1])]
        {
            let it = menu_item(self.mtm, title, sel!(rowAct:), "");
            unsafe { it.setTarget(Some(self.target)) };
            it.setTag(tag(what));
            it.setEnabled(on);
            if let Some(menu) = p.menu() {
                menu.addItem(&it);
            }
        }
        p.setBezelStyle(NSBezelStyle::FlexiblePush); // as tall as the buttons beside it
        size(&p, Some(44.0), Some(24.0));
        p
    }

    /// What belongs to the Mac and the app, not to one machine.
    fn general(&mut self) -> Views {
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
                "Open Linux When Gnomac Opens",
                "The machine you used last opens by itself.",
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
            self.button_row(
                "hand.raised.fill",
                NSColor::systemBlueColor(),
                "macOS Permissions",
                "macOS asks once whether Gnomac may use the camera, the microphone or Bluetooth, for all machines. Each machine has its own switches on top.",
                "Open Settings",
                act::PRIVACY,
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
        for page in [self.home(), self.apps(), self.import(), self.permissions(), self.sharing(), self.network(), self.machine(), self.list(), self.general()] {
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
        for inner in [true, false] {
            let side = NSStackView::new(mtm);
            side.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
            side.setAlignment(NSLayoutAttribute::Leading);
            side.setSpacing(6.0);
            side.setEdgeInsets(NSEdgeInsets { top: if inner { 48.0 } else { 60.0 }, left: 16.0, bottom: 20.0, right: 16.0 });
            if inner {
                let back = self.button("Machines", act::BACK);
                back.setBordered(false);
                back.setImage(symbol("chevron.left", 12.0).as_deref());
                back.setImagePosition(NSCellImagePosition::ImageLeft);
                back.setFont(Some(&NSFont::systemFontOfSize(13.0)));
                back.setContentTintColor(Some(&NSColor::controlAccentColor()));
                back.setToolTip(Some(&ns("All machines (⌘[)")));
                let name = label(mtm, "", 15.0, true, None);
                one_line(&name);
                size(&name, Some(SIDEBAR - 48.0), None);
                self.ui.labels.push((lbl::NAME, name.clone()));
                let head = vstack(mtm, &[&back, &name], 10.0);
                head.setEdgeInsets(NSEdgeInsets { top: 0.0, left: 8.0, bottom: 0.0, right: 0.0 });
                side.addView_inGravity(&head, NSStackViewGravity::Top);
                side.setCustomSpacing_afterView(12.0, &head);
            }
            for (i, (name, sym, color)) in PAGES.iter().enumerate().filter(|(i, _)| (*i < MACHINES) == inner) {
                let t = tile(mtm, sym, &color(), 26.0);
                let l = label(mtm, name, 14.0, false, None);
                let item = hstack(mtm, &[&t, &l], 10.0);
                item.setEdgeInsets(NSEdgeInsets { top: 5.0, left: 8.0, bottom: 5.0, right: 8.0 });
                size(&item, Some(SIDEBAR - 32.0), None);
                self.over(&item, name, sel!(page:), i as isize);
                side.addView_inGravity(&item, NSStackViewGravity::Top);
                self.ui.sidebar.push((item, l));
            }
            pin_top(&side, &sidebar, SIDEBAR);
            self.ui.levels.push(side);
        }
        let version = label(mtm, &format!("Version {}", env!("CARGO_PKG_VERSION")), 12.0, false, Some(NSColor::secondaryLabelColor()));
        let log = self.button("Show Log…", act::LOG);
        log.setBordered(false);
        log.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        let footer = vstack(mtm, &[&version, &log], 2.0);
        // a place of its own: as the stack's bottom view it sometimes ended up right under the pages
        footer.setFrame(NSRect::new(NSPoint::new(28.0, 20.0), NSSize::new(SIDEBAR - 40.0, 40.0)));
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
        item("Set Up Linux…", act::NEW, "");
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let fs = item("Full Screen", act::FULLSCREEN, "f");
        fs.setKeyEquivalentModifierMask(NSEventModifierFlags::Control | NSEventModifierFlags::Option | NSEventModifierFlags::Command);
        item("Shut Down Linux", act::CLOSE, "");
        item("Update System", act::UPDATE, "");
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        item("Mac Camera in Linux", pref("camera"), "");
        item("Mac Microphone in Linux", pref("mic"), "");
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
        self.ui.status_menu = Some(menu);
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

/// A label for what the user named: never more than its line.
fn one_line(l: &NSTextField) {
    l.setMaximumNumberOfLines(1);
    l.cell().expect("a label's cell").setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
}

define_class!(
    /// Starts at the top; AppKit's own starts at the bottom.
    #[unsafe(super(NSClipView))]
    #[thread_kind = MainThreadOnly]
    #[name = "GnomacClip"]
    struct FromTop;

    impl FromTop {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool {
            true
        }
    }
);

/// `v`, which is `height` tall, in a place of `room`.
fn scrolled(mtm: MainThreadMarker, v: &NSView, height: f64, room: f64) -> Retained<NSView> {
    let s = NSScrollView::new(mtm);
    let clip: Retained<FromTop> = unsafe { msg_send![mtm.alloc::<FromTop>(), init] };
    s.setContentView(&clip);
    s.setDrawsBackground(false);
    s.setHasVerticalScroller(true);
    v.setTranslatesAutoresizingMaskIntoConstraints(true);
    v.setFrameSize(NSSize::new(CARD, height));
    s.setDocumentView(Some(v));
    size(&s, Some(CARD), Some(room));
    view(&s)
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

pub(super) fn menu_item(mtm: MainThreadMarker, title: &str, action: objc2::runtime::Sel, key: &str) -> Retained<NSMenuItem> {
    unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns(title), Some(action), &ns(key)) }
}

/// The menus: the app's own, Edit and Window. The keys work only through them.
fn main_menu(mtm: MainThreadMarker, target: &AnyObject) -> Retained<NSMenu> {
    let back = menu_item(mtm, "Machines", sel!(rowAct:), "[");
    unsafe { back.setTarget(Some(target)) };
    back.setTag(act::BACK);
    let others = menu_item(mtm, "Hide Others", sel!(hideOtherApplications:), "h");
    others.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Option);
    let line = || NSMenuItem::separatorItem(mtm);
    let app = [
        back,
        line(),
        menu_item(mtm, "Hide Gnomac", sel!(hide:), "h"),
        others,
        menu_item(mtm, "Show All", sel!(unhideAllApplications:), ""),
        line(),
        menu_item(mtm, "Quit Gnomac", sel!(terminate:), "q"),
    ];
    let edit = [
        menu_item(mtm, "Undo", sel!(undo:), "z"),
        menu_item(mtm, "Redo", sel!(redo:), "Z"), // a capital: with ⇧
        line(),
        menu_item(mtm, "Cut", sel!(cut:), "x"),
        menu_item(mtm, "Copy", sel!(copy:), "c"),
        menu_item(mtm, "Paste", sel!(paste:), "v"),
        menu_item(mtm, "Select All", sel!(selectAll:), "a"),
    ];
    let window = [menu_item(mtm, "Minimize", sel!(performMiniaturize:), "m"), menu_item(mtm, "Close Window", sel!(performClose:), "w")];
    let main = NSMenu::new(mtm);
    for (title, items) in [("Gnomac", &app[..]), ("Edit", &edit[..]), ("Window", &window[..])] {
        let (item, menu) = (NSMenuItem::new(mtm), NSMenu::initWithTitle(mtm.alloc(), &ns(title)));
        items.iter().for_each(|i| menu.addItem(i));
        item.setSubmenu(Some(&menu));
        main.addItem(&item);
    }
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

/// Where the window opens. GNOMAC_PAGE=n: on page n, of the machine used last (docs screenshots). Else the list, but with one machine
/// that machine: there is nothing to choose, and the way back is in the sidebar.
fn open_first(ctrl: &Controller) {
    let asked = std::env::var("GNOMAC_PAGE").ok().and_then(|p| p.parse().ok()).filter(|p| *p < PAGES.len());
    match (asked, all().as_slice()) {
        (Some(p), _) if p < MACHINES => ctrl.enter(&Config::load().machine, p),
        (Some(p), _) => ctrl.show_page(p),
        (None, [one]) => ctrl.enter(&one.name, 0),
        _ => ctrl.show_page(MACHINES),
    }
}

pub(super) fn save_picture(v: &NSView, file: &str) {
    v.layoutSubtreeIfNeeded();
    let png = v.bitmapImageRepForCachingDisplayInRect(v.bounds()).and_then(|rep| {
        v.cacheDisplayInRect_toBitmapImageRep(v.bounds(), &rep);
        unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }
    });
    if let Err(e) = std::fs::write(file, png.expect("a picture").to_vec()) {
        eprintln!("{file}: {e}");
    }
}

/// A picture of the page in a file. `clicks` (GNOMAC_CLICK, for tests) come first, comma-separated: an app's id clicks its box,
/// "install" the button, "undo" the one beside it; "yes" or "no" is the answer to questions from then on, which are printed
/// (without one: no); "launch" is the big button; "cancel" the one that stops a download; "setup" runs setup; "offer" asks what a newer Gnomac asks about a running machine; "say" prints the Apps page as text, and how the import went; "wait" waits for the work to end; a number waits that many
/// seconds; "file.png" takes a picture in between. On the outer level: "machines" and "general" are the pages, "back" the way there,
/// "new" the button, "enter:M", "open:M", "rename:M", "stop:M", "delete:M" and "cancel:M" what a row does (M: its folder), "list" prints the
/// list as text; "desktop:N" and "type:TEXT" are what is chosen and typed in the next question, "ask:file.png" is a picture of it.
fn picture(ctrl: &Controller, root: &NSView, file: &str, clicks: &str) {
    *ANSWER.lock().unwrap() = Some(Answer { yes: false, text: None, desktop: None, file: None });
    let answer = |f: &dyn Fn(&mut Answer)| f(ANSWER.lock().unwrap().as_mut().expect("the answer"));
    VISIBLE.store(true, Ordering::SeqCst);
    ctrl.follow();
    open_first(ctrl);
    let m = || cfg().machine;
    for step in clicks.split(',').filter(|s| !s.is_empty()).chain([file]) {
        ctrl.follow();
        if !is_busy(&m()) {
            let st = app::status(&cfg(), true);
            side(&m(), |s| {
                s.status = Some(st);
                s.settle();
            });
        }
        ctrl.redraw();
        match step {
            "say" => ctrl.say(),
            "wait" => {
                while is_busy(&m()) {
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
            "install" => ctrl.click(act::INSTALL),
            "undo" => ctrl.click(act::UNDO),
            "import" => ctrl.click(act::CHROME_IMPORT),
            "yes" | "no" => answer(&|a| a.yes = step == "yes"),
            "machines" => ctrl.show_page(MACHINES),
            "general" => ctrl.show_page(GENERAL),
            "back" => ctrl.click(act::BACK),
            "new" => ctrl.handle(act::NEW),
            "list" => ctrl.say_list(),
            _ if step.contains(':') => {
                let (what, on) = step.split_once(':').unwrap();
                let row = |what| ctrl.handle_for(on, what);
                match what {
                    "enter" => row(act::ENTER),
                    "open" => row(act::LAUNCH),
                    "rename" => row(act::RENAME),
                    "stop" => row(act::CLOSE),
                    "delete" => row(act::DELETE),
                    "cancel" => row(act::CANCEL),
                    "desktop" => answer(&|a| a.desktop = on.parse().ok()),
                    "type" => answer(&|a| a.text = Some(on.into())),
                    "ask" => answer(&|a| a.file = Some(on.into())),
                    "page" => ctrl.show_page(on.parse().unwrap()),
                    _ => eprintln!("{step}: what is that?"),
                }
            }
            "launch" => ctrl.handle(act::LAUNCH),
            "offer" => ctrl.offer_setup_upgrade(),
            "cancel" => ctrl.click(act::CANCEL),
            "setup" => ctrl.handle(act::REPAIR), // as the first launch does it, without opening the desktop
            id if EXTRAS.iter().any(|e| e.0 == id) => ctrl.click(extra_tag(id)),
            n if n.parse::<u64>().is_ok() => std::thread::sleep(Duration::from_secs(n.parse().unwrap())),
            file => save_picture(root, file),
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
    if let (Some(_), Ok(dark)) = (&file, std::env::var("GNOMAC_DARK")) {
        let name = unsafe { if dark == "0" { NSAppearanceNameAqua } else { NSAppearanceNameDarkAqua } };
        ns_app.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
    }
    let window = window(mtm);
    let ctrl = mtm.alloc::<Controller>().set_ivars(RefCell::new(Ui::default()));
    let ctrl: Retained<Controller> = unsafe { msg_send![super(ctrl), init] };
    let target: &AnyObject = ctrl.as_ref();

    app::take_over();
    let mut b = Builder::new(mtm, target);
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
    ns_app.setMainMenu(Some(&main_menu(mtm, target)));

    *ctrl.ivars().borrow_mut() = b.ui;
    ctrl.follow();
    open_first(&ctrl);
    ns_app.setDelegate(Some(ProtocolObject::from_ref(&*ctrl)));
    let timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(0.5, target, sel!(tick:), None, true) };
    unsafe { NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSModalPanelRunLoopMode) }; // alerts don't stop it
    unsafe {
        let center = NSNotificationCenter::defaultCenter();
        center.addObserver_selector_name_object(target, sel!(uncovered:), Some(NSWindowDidChangeOcclusionStateNotification), Some(&window));
    }
    poller();
    window.center();
    ctrl.redraw();
    ctrl.show();
    let c = Config::load();
    if c.launch_on_open && all().iter().any(|m| m.name == c.machine && !m.unfinished) {
        ctrl.handle_for(&c.machine, act::LAUNCH);
    }
    let _keep = (status_item, ctrl);
    ns_app.run();
}
