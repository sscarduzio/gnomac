# Architecture

![Gnomac architecture](docs/architecture.svg)

- **Gnomac.app** finds OrbStack's `orbctl` in the OrbStack bundle and drives the machine configured in settings
  (for example `wlgpu`). Every guest asset is compiled into the binary.
- Setup writes the assets to `/opt/gnomac` and records each finished step and its version in
  `~/.local/state/gnomac/steps`.

## Source
| File | Role |
|---|---|
| `src/orb.rs` | Finds OrbStack (app bundle, version ≥ 2.3.0, `orbctl` inside the bundle since Finder apps have no Homebrew PATH); parses `orbctl list/snapshot list/apps list --format json`; runs scripts in the machine (`orbctl run -m M bash -s`, script on stdin) |
| `src/provision.rs` | The ordered step list, the asset table (`include_str!`), versioning and the skip/run rule |
| `src/app.rs` | Operations shared by GUI and CLI: status, setup, open/close window, export, delete; settings file |
| `src/bridge.rs` | Camera/mic: in-process capture on/off + guest unit on/off |
| `src/gui/` | AppKit window + menu-bar item via `objc2`: `mod.rs` (shared state, worker, poller, controller), `actions.rs` (what controls do, redraw), `pages.rs` (widgets, pages), `hotkey.rs` (Control-Option-Command-F) |
| `src/ax.rs` | Accessibility: trusted check, permission request, real full screen for the GNOME window |
| `guest/` | Everything that runs in the machine; `steps.sh` holds every step's `check_`/`apply_` |
| `src/capture.swift` | Camera/mic capture (AVFoundation, VideoToolbox JPEG, TCP); `build.rs` links it into the binary |

## Provisioning model
- A step is skipped only if the machine recorded its **current version** and its **check passes**. So:
  a failed run resumes at the failed step; a new app version redoes only changed steps; drift (a mutter update
  that outdates the patched viewer, a Mesa update that outdates the Flatpak driver copy) is repaired by "Repair".
  A viewer older than the installed mutter shows in the status ("Repair to rebuild the viewer"), and opening GNOME
  then stops at once with that message instead of waiting 90 s for a window that can't come.
- A step's version is its number plus a hash (FNV-1a) of the assets it consumes and of its own `check_`/`apply_`
  text in `steps.sh`, so editing `guest/mdk/*.patch` or a step rebuilds it on every machine without anyone bumping a
  number. Helpers a step calls aren't hashed: bump the step's number when changing one.
- Guest binaries are never shipped: the layer and the viewer are compiled in the machine from embedded sources
  and Fedora's own source RPM, so they always match the installed mutter/Mesa and are reproducible.
- `apply_` runs as the default user; root parts use `sudo -n` (OrbStack machines have passwordless sudo).
- Scripts are wrapped in `{ … } </dev/null` so bash parses all of the script before running it, and no command can
  read the rest of the script from stdin.

## Trust model
The Mac account is the security boundary; the machine has one user with passwordless sudo (OrbStack's default).
Setup removes every Linux-side prompt that would only stop that same user: polkit allows all actions for wheel,
the login keyring is unencrypted, GNOME's lock screen and user switching are locked down. Isolation from other
Mac users and from the network is OrbStack's job (its machines are reachable only from this Mac).

## The GNOME session's process tree
`gnome-session.sh` re-execs itself as `sudo unshare -m` to bind-mount the patched viewer privately. sudo would
open a PAM/logind session and move GNOME into a new `session-*.scope`, outside the user unit, so stopping the unit
would leave GNOME running; a sudoers drop-in sets `!pam_session` for `unshare`.

## GUI
`objc2` + AppKit, no UI toolkit: native controls, dark mode and accessibility for free, a ~0.7 MB app, no web view.
`egui`/`iced`/`slint` would draw non-native widgets and pull a renderer for what is two dozen buttons and labels.
The cost is some `unsafe` and verbose constructors, contained in `src/gui/`. The look (sidebar of colored symbol tiles,
a hero card, cards of switch rows) is plain `NSStackView`s with layer-backed rounded fills; there are no nibs.
Preferences live in the Mac-side settings file and are pushed into the machine by `guest/prefs.sh` (gsettings on
the live GNOME session bus, `~/.config/gnomac/prefs.env` for the viewer, `systemctl --user enable/disable`).
Immersive Mode is the viewer patch `MDK_FULLSCREEN=1` → `gtk_window_fullscreen`, which OrbStack maps to macOS full screen. The live toggle
(`gnomac fullscreen`, Control-Option-Command-F as a Carbon hot key, no permission) sends SIGUSR1 to the viewer
(patch 0003); Gnomac first checks the running viewer has that handler, since SIGUSR1 kills an older one.
Work runs on threads that write to one `Mutex`; a 0.5 s main-thread timer redraws from it, and a poller refreshes
status every 3 s while the window is on screen or something is changing, every 30 s otherwise. It never starts a
stopped machine (`orbctl run` would): it checks the state again right before looking inside, and doesn't look
inside while an action runs. Its `orbctl` queries are killed after 20 s. A panicking action ends as an error
instead of leaving the app busy. Settings are read from disk for every change (`gnomac set` in a terminal changes
them too) and written atomically; a `GNOMAC_MACHINE` override is never saved. Turning a bridge on or off while the
machine is stopped only saves the setting: opening GNOME brings the units in line, and refreshes the saved GUI
environment (`session.env`) from OrbStack's current one.

## Finding the GNOME window
OrbStack's `apps list` gives titles but not machines. The viewer patch sets the title from `MDK_WINDOW_TITLE`
("GNOME — <machine>"), so several machines can each run a GNOME window.

## Desktops
`provision::Desktop` is the table of desktops. Steps in `STEPS` belong to one desktop or (most of them) to all; the
machine records its own in `~/.config/gnomac/desktop`. `GNOMAC_DESKTOP` overrides the setting, like `GNOMAC_MACHINE`.

| | GNOME | KDE Plasma |
|---|---|---|
| Steps of its own | desktop, buildtools, viewer, gnome, session | kdedesktop, kdekeys, kde, kdesession |
| Session | `gnome-shell --devkit` on a private bus, patched viewer | `startplasma-wayland`: systemd units on the user bus, KWin nested (`kde/kwin.conf`: scale 2) |
| Window found by | exact title "GNOME — machine" | title prefix "KDE Wayland Compositor " |
| Keys from the Mac | mutter's RemoteDesktop API | `kde/kde-keys`, a client of KWin's fake-input protocol; its .desktop file grants access, so no dialog |
| Preferences | `prefs.sh` (gsettings) | `kde/prefs.sh` (kwriteconfig6 `--notify`, plasma-apply-colorscheme) |
| No lock, no sleep | locked dconf defaults | `kwin_wayland --no-lockscreen`, immutable `/etc/xdg/{kscreenlockerrc,powerdevilrc}` |
| Power menu | `session-manager.py` | `kde/shutdown.py` replaces `org.kde.Shutdown` (Plasma's own only logs out: no seat) |
| Clipboard | forwarded by mutter's viewer (patch 0005: it offered types it couldn't serve, so some copies emptied the Mac's clipboard) | Gnomac's own bridge: `src/clip.rs` and `clip-sink.py` (TCP 5603); KWin's nested backend has no clipboard code |
| Passwords | gnome-keyring, passwordless login keyring | the same; KWallet is off |

Two things exist only because Plasma runs on the user bus:
- **Portal** (`kde/portal-name.py`): OrbStack's `settings-portal` holds `org.freedesktop.portal.Desktop` there, answers
  only the dark-style question and can't be replaced. A placeholder takes the name before Plasma starts and hands it to
  `xdg-desktop-portal --replace`. It also waits for OrbStack to finish resetting `WAYLAND_DISPLAY`, or apps started
  by systemd would open outside Plasma.
- **Stop time** (`kde/stop.conf`): plasmashell doesn't quit while the Mac's screen sleeps; it gets 3 s, not 40.

Frame rate: KWin follows the Mac display's rate and apps animate at it (Chrome: 48 fps on a 48 Hz display in Low Power
Mode). `vkcube`'s strict FIFO mode gets half of that; it is not a measure of Plasma.

## Bridges
Capture runs inside the Gnomac process (Swift static library, C API `gnomac_capture_*`), so macOS asks camera/mic
permission for Gnomac itself; the poller keeps it in line with the saved `camera=`/`mic=` setting while the machine
runs, so the CLI only changes the setting. **On demand:** Gnomac stays connected to the guest's `cam-sink.py` /
`mic-sink.py`, which watch PipeWire links to "Mac Camera" / "Mac Microphone" and send `1` (in use) / `0` (idle) back;
the Mac device runs, and its light/indicator is on, only while a Linux app uses it. A black frame at start makes the
camera visible to apps before any Mac frame arrives.

**Authentication** (`guest/sinkauth.py`, shared by `key-sink`, `cam-sink`, `mic-sink`): the ports are reachable from
every OrbStack machine and container, so each connection first sends the token from `~/.config/gnomac/bridge.token`
(0600, made once; Gnomac reads it with `orbctl run`), as one line within 5 s. The service answers `ok` once it can take
input (the key helper only after its RemoteDesktop session is up); Gnomac counts a connection as live only after
that, and stops taking Cmd from macOS the moment a write fails. A newly authenticated client replaces the current
one, so a stale connection can't hold a bridge. `scripts/test_sinkauth.py` checks the handshake in CI.

## Releases, signing and notarization
`scripts/bundle.sh` → `scripts/sign.sh app` → `scripts/dmg.sh` → `scripts/sign.sh dmg`, driven by
`.github/workflows/release.yml` on a `v*` tag. Signing (hardened runtime; the helper gets the camera and audio-input
entitlements) and notarization run only when their secrets exist; until then releases are ad-hoc signed and users
allow them once in System Settings → Privacy & Security → Open Anyway. The same workflow bumps the Homebrew cask in `<owner>/homebrew-tap` when
`TAP_GITHUB_TOKEN` is set. Details: [docs/releasing.md](docs/releasing.md).

## Cmd capture

`src/keys.rs`: `Capture` is the decision table (what to swallow, which evdev keys to send), unit-tested without
macOS; `keys::tap` is a session event tap (not the HID tap) on the main run loop, created only with the setting on
and Accessibility granted. It checks the front window when Cmd goes down (frontmost app is OrbStack's
`dev.kdrag0n.MacVirt.wayland-host` and its front window covers a screen) and every half second. Keys go as
`"<evdev> <1|0>"` lines over TCP to `guest/key-sink.py`, which injects them with mutter's RemoteDesktop D-Bus API
(`NotifyKeyboardKeycode`) on gnome-shell's bus and releases held keys when the connection drops. A lone Cmd tap
becomes an Alt tap because GNOME's overlay key here is Alt_L (Option).

## New machines

`image::new_machine` uses `orbctl create fedora:<FEDORA>` when `orbctl create --list` offers that release
(`catalog_has`, unit-tested), and otherwise the official-image fallback below (`GNOMAC_SOURCE=official` forces it,
for testing). Both end with the same self-check. The fallback in `src/image.rs` holds everything that depends on
OrbStack's machine format: `docker pull
registry.fedoraproject.org/fedora:<FEDORA>` (the Docker CLI bundled with OrbStack), a build container that adds
systemd, systemd-networkd with OrbStack's `eth0.network`, the Mac user (same uid, groups wheel/video/render/input,
`orbstack`), `/etc/sudoers.d/orbstack` and OrbStack's profile/ssh links, then `docker export` re-rooted under
`rootfs/` with macOS `tar -s` (hardlink targets too, symlink targets not) after `_orbstack/v1/config.json`, which
`orbctl import` wants first. The export format is undocumented; it was read from `orbctl export` of a catalog machine.
macOS has no zstd, so the archive is compressed by `zstd` inside the Fedora image. After import, `/etc/resolv.conf`
is linked to `/run/orbstack/resolv.conf` (docker exports it as an empty file) and a self-check waits for network, DNS
and sudo. `FEDORA` is the release for new machines; `TESTED` gates setup on existing ones.

## Power menu and settings link

`gnome-shell --devkit` runs without gnome-session, so nothing owned `org.gnome.SessionManager` and the power menu did
nothing. `guest/session-manager.py` (started by `gnome-session.sh` on the Shell's private bus) implements what the
Shell calls: `CanShutdown`/`CanReboot` (available), `CanSuspend` (unavailable), and `Shutdown`/`Reboot`/`Logout`,
which open the Shell's own `EndSessionDialog`; its `Confirmed*` signal runs `sudo systemctl poweroff` (an OrbStack
machine stops on poweroff), `reboot`, or stops `gnomac-session`. The dialog needs a logind session, so the launcher
sets `XDG_SESSION_ID` to the user's linger session. No inhibitors: apps get SIGTERM from systemd's clean stop.
The `gnomac@gnomac` extension adds the Quick Settings button; it and `gnomac-settings.desktop` run OrbStack's
`mac open gnomac://settings`, handled by `application:openURLs:` in `src/gui/mod.rs` (scheme in Info.plist).

## Session startup (what gnome-session would do)

`session-manager.py` also does gnome-session's startup work, once `org.gnome.Shell` appears on the private bus:
- **gnome-settings-daemon plugins**: `gsd-media-keys` (custom shortcuts, volume and media keys), `keyboard`,
  `a11y-settings`, `housekeeping`, `sharing`, `power`, `color`, `datetime`, `sound`. Fedora ships them only as
  systemd user units bound to `gnome-session.target`, which never starts here, and they must be on the Shell's
  private bus anyway. `gsd-xsettings` is left out (`--no-x11`). A plugin that exits is restarted after 2 s; after 5
  exits within 10 s of starting, it is given up (logged).
- **AT-SPI registry** (`at-spi2-registryd`), same supervision. Without it GTK apps log *Could not activate remote
  peer 'org.a11y.atspi.Registry': unit failed*: the accessibility bus is a `dbus-broker`, which activates services
  only through systemd, and it asks systemd over the private session bus, where there is none.
- **XDG autostart**: `.desktop` files in `/etc/xdg/autostart` and `~/.config/autostart` (a user file overrides a
  system one of the same name), honoring `OnlyShowIn`/`NotShowIn` (`XDG_CURRENT_DESKTOP=GNOME`), `Hidden`,
  `X-GNOME-Autostart-enabled=false` and `AutostartCondition=GSettings <schema> <key>`. Skipped: other conditions
  (`unless-exists`, ...) and `X-GNOME-HiddenUnderSystemd=true` entries, which systemd user units already run (e.g.
  localsearch; a second copy would fight over its database).

Everything started here inherits `WAYLAND_DISPLAY=gnome-wl` and lives in `gnomac-session.service`'s cgroup, so it
ends with the session. Its output goes to `$XDG_RUNTIME_DIR/gnomac-session.log` (`session-manager: ...` lines).
Known harmless warnings: gsd plugins log *No such method RegisterClient* (the stand-in has no client registration)
and gsd-media-keys *Could not create transient scope* (no systemd on the private bus; launched commands stay in the
session's cgroup).

`gdm` comes with the `gnome-shell` package. Setup masks it: GNOME here starts as `gnomac-session`, not from a display
manager, and while gdm is on the system bus the Shell creates its screen shield (whose unlock needs gdm's greeter)
and deletes `~/.local/share/gnome-shell/lock-warning-shown` at every start, bringing back the "Screen Lock disabled"
notice.
