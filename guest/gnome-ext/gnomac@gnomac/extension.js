// SPDX-License-Identifier: GPL-2.0-or-later
// GNOME lets no program outside watch the clipboard (no data-control) or ask every window to close; the Shell itself can.
// clip-sink.py (through gnome/clip.py) and gnomac-quit call this. Contents go through files in XDG_RUNTIME_DIR, which is memory and private to the user.
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as QuickSettings from 'resource:///org/gnome/shell/ui/quickSettings.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

// Gnomac comes to the front on its settings.
const openSettings = () => GLib.spawn_async(null, ['/usr/bin/python3', '/opt/gnomac/open.py', 'settings'], null, 0, null);
Gio._promisify(Gio.DBusConnection.prototype, 'call');
const XML = `<node><interface name="dev.gnomac.Shell">
<method name="Types"><arg type="as" direction="out"/></method>
<method name="Read"><arg type="s" direction="in"/><arg type="s" direction="in"/></method>
<method name="Write"><arg type="s" direction="in"/><arg type="s" direction="in"/></method>
<method name="Quit"/><signal name="Changed"/></interface></node>`;
const CLIP = Meta.SelectionType.SELECTION_CLIPBOARD;

export default class Gnomac extends Extension {
    enable() {
        this._sel = global.display.get_selection();
        this._bus = Gio.DBusExportedObject.wrapJSObject(XML, this);
        this._bus.export(Gio.DBus.session, '/dev/gnomac/Shell');
        this._name = Gio.bus_own_name_on_connection(Gio.DBus.session, 'dev.gnomac.Shell', 0, null, null);
        this._sel.connectObject('owner-changed', (s, type) => { if (type === CLIP) this._bus.emit_signal('Changed', null); }, this);
        global.backend.get_monitor_manager().connectObject('monitors-changed', () => this._scale(), this);
        this._scale();
        const button = new QuickSettings.QuickToggle({title: 'Gnomac', subtitle: 'Settings on the Mac', iconName: 'preferences-system-symbolic', toggle_mode: false});
        button.connect('clicked', () => { Main.panel.closeQuickSettings(); openSettings(); });
        this._indicator = new QuickSettings.SystemIndicator();
        this._indicator.quickSettingsItems.push(button);
        Main.panel.statusArea.quickSettings.addExternalIndicator(this._indicator);
        // Restart and Shut Down would say "Other users are logged in" and list the Mac's own ssh connections
        Main.endSessionDialog._loadSessions = async () => {};
    }
    disable() {
        delete Main.endSessionDialog._loadSessions;
        this._indicator.quickSettingsItems.forEach(i => i.destroy());
        this._indicator.destroy();
        global.backend.get_monitor_manager().disconnectObject(this);
        this._sel.disconnectObject(this);
        this._stop();
        Gio.bus_unown_name(this._name);
        this._bus.unexport();
    }

    // The Mac's own scale, which the engine tells through the screen's size in mm: 192 dots per inch are 2, 96 are 1. Or the most GNOME allows (its desktop
    // is at least 600x600 points big). By itself GNOME takes another one for each window size
    async _scale() {
        const call = (method, args) => Gio.DBus.session.call('org.gnome.Mutter.DisplayConfig', '/org/gnome/Mutter/DisplayConfig', 'org.gnome.Mutter.DisplayConfig', method, args, null, 0, -1, null);
        try {
            const [serial, monitors, logical] = (await call('GetCurrentState', null)).recursiveUnpack();
            const [[name], modes] = monitors[0], mode = modes.find(m => m[6]['is-current']);
            const mm = (await call('GetResources', null)).recursiveUnpack()[2][0][7]['width-mm'];
            const best = Math.max(...mode[5].filter(s => s <= Math.max(1, Math.round(mode[1] * 25.4 / mm / 96))));
            if (Math.abs(logical[0][2] - best) > 0.01)
                await call('ApplyMonitorsConfig', new GLib.Variant('(uua(iiduba(ssa{sv}))a{sv})', [serial, 1, [[0, 0, best, 0, true, [[name, mode[0], {}]]]], {}]));
        } catch (e) { logError(e, 'gnomac: scale'); }
    }

    Types() { return this._sel.get_mimetypes(CLIP); }
    ReadAsync([mime, path], call) {
        const out = Gio.File.new_for_path(path).replace(null, false, Gio.FileCreateFlags.PRIVATE, null);
        this._sel.transfer_async(CLIP, mime, -1, out, null, (s, r) => {
            try { s.transfer_finish(r); out.close(null); call.return_value(null); } catch (e) { call.return_dbus_error('dev.gnomac.Error', e.message); }
        });
    }
    Write(mime, path) { this._sel.set_owner(CLIP, Meta.SelectionSourceMemory.new(mime, new GLib.Bytes(GLib.file_get_contents(path)[1]))); }

    // As quit.js in KWin: every window is asked to close, and Linux shuts down once none is left. "Cancel" leaves everything as it is
    _left() { return global.get_window_actors().map(a => a.meta_window).filter(w => w.window_type === Meta.WindowType.NORMAL && !w.skip_taskbar); }
    _look() {
        if (this._left().length)
            return;
        this._stop();
        Gio.DBus.session.call('org.freedesktop.systemd1', '/org/freedesktop/systemd1', 'org.freedesktop.systemd1.Manager', 'StartUnit',
            new GLib.Variant('(ss)', ['gnomac-off.service', 'replace']), null, 0, -1, null, null);
    }
    _stop() {
        global.window_manager.disconnectObject(this);
        if (this._giveUp) GLib.source_remove(this._giveUp);
        this._giveUp = 0;
    }
    Quit() {
        this._stop();
        global.window_manager.connectObject('destroy', () => GLib.idle_add(GLib.PRIORITY_DEFAULT, () => { if (this._giveUp) this._look(); return false; }), this);
        this._giveUp = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 60, () => { this._giveUp = 0; this._stop(); return false; });
        this._left().forEach(w => w.delete(global.get_current_time()));
        this._look();
    }
}
