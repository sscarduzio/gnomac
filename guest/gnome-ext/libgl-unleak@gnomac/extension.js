// Mesa read LIBGL_ALWAYS_SOFTWARE when the Shell's EGL display was created, before extensions load.
// Unsetting it now keeps the Shell on llvmpipe but stops apps spawned by the Shell from inheriting it.
import GLib from 'gi://GLib';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

export default class LibglUnleak extends Extension {
    enable() { GLib.unsetenv('LIBGL_ALWAYS_SOFTWARE'); }
    disable() {} // ponytail: no restore; the Shell's own GL is already initialised
}
