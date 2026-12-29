// SPDX-License-Identifier: GPL-2.0-or-later
// From the engine (gnomac-krun). Runs in KWin (quit.sh) when the Mac window is closed: every window is asked to close, and Linux shuts down once none is left.
// KDE's own log-out is not enough: it goes on 2 minutes after "Cancel" and the text is gone; and it takes 5 s longer.
const left = () => workspace.windowList().filter(w => w.normalWindow && !w.skipTaskbar);
const giveUp = new QTimer(); giveUp.singleShot = true; giveUp.interval = 60000; let on = true;
giveUp.timeout.connect(() => { on = false; }); // answered "Cancel": everything stays as it is
const look = () => { if (!on) return; if (left().length) { giveUp.start(); return; } on = false; callDBus("org.freedesktop.systemd1", "/org/freedesktop/systemd1", "org.freedesktop.systemd1.Manager", "StartUnit", "gnomac-off.service", "replace"); };
// A program with a dialog open (Open File) closes the dialog only: then it is asked again. Not after a dialog that came later: that was its question, answered
const parents = {}; left().forEach(w => { if (w.transientFor) parents[w.internalId] = w.transientFor; });
workspace.windowAdded.connect(look); workspace.windowRemoved.connect(w => { if (on && parents[w.internalId]) parents[w.internalId].closeWindow(); look(); });
left().forEach(w => w.closeWindow()); look();
