import GLib from 'gi://GLib';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as QuickSettings from 'resource:///org/gnome/shell/ui/quickSettings.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

// OrbStack's `mac` command opens the URL on the Mac: Gnomac comes to the front on its settings.
const openSettings = () => GLib.spawn_async(null, ['/opt/orbstack-guest/bin/mac', 'open', 'gnomac://settings'], null, 0, null);

export default class Gnomac extends Extension {
    enable() {
        // Mesa read LIBGL_ALWAYS_SOFTWARE when the Shell's EGL display was created, before extensions load.
        // Unsetting it now keeps the Shell on llvmpipe but stops apps spawned by the Shell from inheriting it.
        GLib.unsetenv('LIBGL_ALWAYS_SOFTWARE');
        const button = new QuickSettings.QuickToggle({title: 'Gnomac', subtitle: 'Settings on the Mac', iconName: 'preferences-system-symbolic', toggle_mode: false});
        button.connect('clicked', () => { Main.panel.closeQuickSettings(); openSettings(); });
        this._indicator = new QuickSettings.SystemIndicator();
        this._indicator.quickSettingsItems.push(button);
        Main.panel.statusArea.quickSettings.addExternalIndicator(this._indicator);
    }

    disable() {
        this._indicator?.quickSettingsItems.forEach(i => i.destroy());
        this._indicator?.destroy();
        this._indicator = null;
    }
}
