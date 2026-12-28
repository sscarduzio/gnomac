# Architecture

![Gnomac architecture](docs/architecture.svg)

- **Gnomac.app** finds OrbStack's `orbctl` in the OrbStack bundle and drives the machine configured in settings
  for the chosen desktop. Every guest asset is compiled into the binary.
- Setup writes the desktop's assets to `/opt/gnomac` and records each finished step and its version in
  `~/.local/state/gnomac/steps`.

## Source
| File | Role |
|---|---|
| `src/orb.rs` | Finds OrbStack (app bundle, version ≥ 2.3.0, `orbctl` inside the bundle since Finder apps have no Homebrew PATH); parses `orbctl list/snapshot list/apps list --format json`; runs scripts in the machine (`orbctl run -m M bash -s`, script on stdin) |
| `src/provision.rs` | What differs between GNOME and KDE (`Desktop`), the ordered step list, the asset table (`include_str!`), versioning, the skip/run rule, what a machine recorded |
| `src/app.rs` | Operations shared by GUI and CLI: status, setup, open/close window, export, delete; settings file |
| `src/bridge.rs` | Everything the bridges share: ports, tokens, `dial`, retry pauses; camera/mic capture on/off and state |
| `src/keys.rs`, `src/keys/tap.rs` | Cmd as Super: what to capture (pure, tested); the event tap and the key helper's connection |
| `src/clip.rs` | Clipboard bridge for KDE Plasma |
| `src/gui/` | AppKit window + menu-bar item via `objc2`: `mod.rs` (shared state, worker, poller, controller), `actions.rs` (what controls do, redraw), `text.rs` (every status text, pure and tested), `pages.rs` (widgets, one function per page), `hotkey.rs` (Control-Option-Command-F) |
| `src/ax.rs` | Accessibility: trusted check, permission request, the desktop window's title and real full screen |
| `guest/` | Everything that runs in the machine; `steps.sh` holds every step's `check_`/`apply_` |
| `src/capture.swift` | Camera/mic capture (AVFoundation, VideoToolbox JPEG, TCP); `build.rs` links it into the binary |

## Provisioning model
- A step is skipped only if the machine recorded its **current version** and its **check passes**. So:
  a failed run resumes at the failed step; a new app version redoes only changed steps; drift (a mutter update
  that outdates the patched viewer, a Mesa update that outdates the Flatpak driver copy) is repaired by "Repair".
  A viewer older than the installed mutter shows in the status, and opening GNOME
  then stops at once with that message instead of waiting 90 s for a window that can't come.
- A step's version is its number plus a hash (FNV-1a) of the assets it consumes and of its code in `steps.sh`: `check_`,
  `apply_`, and every variable and helper they use, directly or not (`step_code`; comments don't count). Editing
  `guest/mdk/*.patch`, a package list or a helper reruns exactly the steps that use it, on the desktops that use it:
  a KDE-only change means nothing to a GNOME machine.
- **One machine per desktop.** Settings remember a machine for each (`machine.gnome=`, `machine.kde=`). The first thing
  setup writes is the desktop's name, `~/.config/gnomac/desktop`; setup and opening refuse a machine made for the other
  one. Machines from before 0.2.1 have no such file on GNOME: their recorded steps tell.
- **mutter's source** (`mdk/fetch-srpm.sh`): Fedora's repos keep only a release's first and newest builds, so an installed
  mutter in between has no source there. It then comes from Fedora's build system: the signed copy, or the unsigned
  one with the signature kept in its cache. Nothing is built unless the package's Fedora signature verifies. If the
  viewer still can't be built but the one there matches the installed mutter, setup goes on with a warning.
- One setup or update of a machine at a time: a lock file next to the settings, shared by the app and the CLI.
- Guest binaries are never shipped: the layer and the viewer are compiled in the machine from embedded sources
  and Fedora's own source RPM, so they always match the installed mutter/Mesa and are reproducible.
- `apply_` runs as the default user; root parts use `sudo -n` (OrbStack machines have passwordless sudo).
- Scripts are wrapped in `{ … } </dev/null` so bash parses all of the script before running it, and no command can
  read the rest of the script from stdin.

## Trust model
The Mac account is the security boundary; the machine has one user with passwordless sudo (OrbStack's default).
Setup removes every Linux-side prompt that would only stop that same user: polkit allows all actions for wheel,
the login keyring is unencrypted, GNOME's lock screen and user switching are locked down. Isolation from other
Mac users is OrbStack's job. From the network it is not complete: what listens on 0.0.0.0 in a machine is open on all of the Mac's
network interfaces while OrbStack's "Expose ports to LAN" is on, which is why every bridge asks for the token.

## The GNOME session's process tree
`gnome-session.sh` re-execs itself as `sudo unshare -m` to bind-mount the patched viewer privately. sudo would
open a PAM/logind session and move GNOME into a new `session-*.scope`, outside the user unit, so stopping the unit
would leave GNOME running; a sudoers drop-in sets `!pam_session` for `unshare`.

## GUI
`objc2` + AppKit, no UI toolkit: native controls, dark mode and accessibility for free, a 2 MB app, no web view.
`egui`/`iced`/`slint` would draw non-native widgets and pull a renderer for what is two dozen buttons and labels.
The cost is some `unsafe` and verbose constructors, contained in `src/gui/`. The look (sidebar of colored symbol tiles,
a hero card, cards of switch rows) is plain `NSStackView`s with layer-backed rounded fills; there are no nibs.
Preferences live in the Mac-side settings file and are pushed into the machine by `guest/prefs.sh` (gsettings on
the live GNOME session bus, `~/.config/gnomac/prefs.env` for the viewer, `systemctl --user enable/disable`).
Immersive Mode: the window opens maximized (viewer patch 0002, `MDK_FULLSCREEN=1`), then Gnomac switches it to macOS full
screen through Accessibility (`src/ax.rs`), as does the live toggle (`gnomac fullscreen`, Control-Option-Command-F as a
Carbon hot key). OrbStack's own full screen would leave a see-through title strip.
Work runs on threads that write to one `Mutex`; a 0.5 s main-thread timer redraws from it, and a poller refreshes
status every 3 s while the window is on screen or something is changing, every 30 s otherwise. **Nothing may start a
stopped machine**, and `orbctl run` would: everything but setup and opening looks inside through `Orb::peek`, which asks
OrbStack right before whether the machine runs, and has a deadline. No new bridge connection is made while an action
runs (it may be stopping the machine). A question OrbStack didn't answer is shown as unknown, never as "no". A status
is about one machine, and dropped when another one is selected. A panicking action ends as an error instead of leaving
the app busy. Settings are read from disk for every change (`gnomac set` in a terminal changes
them too), read again right before a write, and written atomically; a `GNOMAC_MACHINE` or `GNOMAC_DESKTOP` override is
never saved. Turning a bridge on or off while the
machine is stopped only saves the setting: opening the desktop brings the units in line and refreshes the saved GUI
environment (`session.env`) from OrbStack's current one.

**Preferences** (dark, text size, keyboard layout) are applied one by one, and only when Gnomac's value differs from what it
last applied in that machine (`~/.local/state/gnomac/prefs`, `guest/pref.sh`), on every open, also when the desktop
already started with the machine. So what you change inside Linux stays until you change that preference in Gnomac. A
machine from 0.2.0 or older has no such record: the first open or setup records the current values without applying
them (a switch flipped at that moment is applied). Immersive Mode is read when the desktop starts: an open desktop is
never restarted for it, the app says to reopen it.

**A new mutter needs a new viewer.** Update System builds it before upgrading; if that fails, `mutter` and `gnome-shell`
stay at their versions that time, and the rest is updated. When mutter moved some other way and the viewer doesn't build,
setup still does all its other steps, then reports it.

## Finding the desktop's window
OrbStack's `apps list` gives titles but not machines. The viewer patch sets the title from `MDK_WINDOW_TITLE`
("GNOME — <machine>"), so several machines can each run a GNOME window. Nested KWin has no such option and translates its
title, except the name of its output: Gnomac looks for `WL-0`.

## Desktops
`provision::Desktop` is the table of desktops. Steps in `STEPS` belong to one desktop or (most of them) to all; the
machine records its own in `~/.config/gnomac/desktop`; whatever else differs in the app is a method of `Desktop`. `GNOMAC_DESKTOP` overrides the setting, like `GNOMAC_MACHINE`.

| | GNOME | KDE Plasma |
|---|---|---|
| Steps of its own | desktop, buildtools, viewer, gnome, gnomewall, session | kdedesktop, kdekeys, kde, kdewall, kdesession |
| Session | `gnome-shell --devkit` on a private bus, patched viewer | `startplasma-wayland`: systemd units on the user bus, KWin nested (`kde/kwin.conf`: scale 2) |
| Window found by | exact title "GNOME — machine" | `WL-0` in the title (KWin translates the rest) |
| Keys from the Mac | mutter's RemoteDesktop API | `kde/kde-keys`, a client of KWin's fake-input protocol; its .desktop file grants access, so no dialog |
| Preferences | `prefs.sh` (gsettings) | `kde/prefs.sh` (kwriteconfig6 `--notify`, plasma-apply-colorscheme) |
| GPU workarounds (`guest/layer/`) | 8-bit indices hidden: the Shell drew no text | the same, plus 10-bit color hidden from KWin (`ORB_NO_RGB10`): OrbStack shows it with red and blue swapped. System-wide, because KWin has a file capability and the Vulkan loader then ignores the home folder |
| Default wallpaper (`guest/wallpaper/`) | dconf system default, not locked: a wallpaper the user set wins | a wallpaper package; `kde-default.js` runs once in Plasma (`contents/updates`) and sets it where no picture was ever saved |
| No lock, no sleep | locked dconf defaults | `kwin_wayland --no-lockscreen`, immutable `/etc/xdg/{kscreenlockerrc,powerdevilrc}` |
| Power menu | `session-manager.py` | `kde/shutdown.py` replaces `org.kde.Shutdown` (Plasma's own only logs out: no seat) |
| Clipboard | forwarded by mutter's viewer (patch 0004: it offered types it couldn't serve, so some copies emptied the Mac's clipboard) | Gnomac's own bridge: `src/clip.rs` and `clip-sink.py` (TCP 5603); KWin's nested backend has no clipboard code |
| Passwords | gnome-keyring, passwordless login keyring | the same; KWallet is off |

**Omarchy** (`guest/omarchy/`, experimental) is OrbStack's Arch Linux with Omarchy's package source, its signing key pinned (`omarchy.asc`). Its session is its own
`omarchy-hyprland.service`; ours starts and stops it. Hyprland and its window library aquamarine stay the packaged ones: `window.c`, preloaded, changes what they say
to OrbStack (scale 2, the title "Omarchy — machine", full screen, trackpad scrolling in small steps). The library is set-user-id so that the loader
still takes it should Hyprland's file ever get a capability; it runs nothing as root. Keys: `keys.c`, a client of Hyprland's virtual-keyboard protocol, with the layout of the first keyboard.
It also makes the picture come out right: Hyprland draws a third of a refresh after the Mac asks (at once, every other picture was never seen), the window is declared solid
(or macOS blends each picture with what is behind it), and a full-screen app's own picture goes to the Mac undrawn (`render:direct_scanout`). For that the library corrects the
opaque area Hyprland compares in the wrong unit, and gives the app its buffers back only when the Mac is done with them. An app too slow for that is drawn for as before.
No lock: without `/etc/pam.d/omarchy-lock-password` Omarchy refuses to lock. Clipboard, portal, camera, microphone and passkeys go KDE's ways. Fedora-only
steps (fonts, spare, flatpak, the apps) don't exist there: `Step.desktops`.

Two things exist only because Plasma and Omarchy run on the user bus (the second: Plasma only):
- **Portal** (`portal-name.py`): OrbStack's `settings-portal` holds `org.freedesktop.portal.Desktop` there, answers
  only the dark-style question and can't be replaced. A placeholder takes the name before the desktop starts and hands it to
  `xdg-desktop-portal --replace`. It also waits for OrbStack to finish resetting `WAYLAND_DISPLAY`, or apps started
  by systemd would open outside Plasma.
- **Stop time** (`kde/stop.conf`): plasmashell doesn't quit while the Mac's screen sleeps; it gets 3 s, not 40.

Out of sight: OrbStack answers each frame of a window that can't be seen with "discarded" at once and keeps its buffer (20-32 MB), so KWin drew 60 a
second for nobody. `guest/kde/hidden.c`, in the library preloaded into KWin, passes "discarded" on only when OrbStack asks for a
next frame. Frames that were seen are never held, and nothing is on another display than OrbStack's (the camera test's sway).
`hidden.c` also sets right when a frame was shown: OrbStack 2.3.1 tells it by Linux's raw clock (`CLOCK_MONOTONIC_RAW`), KWin reads it by
`CLOCK_MONOTONIC`, and the two drift apart while OrbStack runs. GNOME's viewer keeps its own beat and doesn't mind.
`scripts/test_hidden.sh` checks both with made-up answers in any order and made-up clocks, under AddressSanitizer.

Video: Chrome decodes H.264, HEVC and VP9 on the Mac's media engine through OrbStack's VA-API driver (`orbva`; `session.env` passes its
`LIBVA_*` on). GNOME's viewer draws on a steady beat (patch 0007), because Chrome takes the moments GNOME reports for the screen's refresh.
It hands the shell's picture to OrbStack in the shell's own buffers, on a surface over its window (patch 0009; `MDK_PASS=0`: drawn by GTK, as before).
The Mac draws GNOME's pointer, with GNOME's image (patch 0008).
KWin passes a picture that changes all the time (video, also in a window) straight on instead of drawing it again, unless it carries a colour
profile and KWin's own screen takes none, as OrbStack's. Chrome marks everything as sRGB. `guest/kde/through.c`, preloaded into KWin, therefore
hides KWin's colour profiles from apps. (OrbStack 2.3.0 takes sRGB and P3 by name, which is too little for KWin to use.)
Raw video (NV12) KWin refuses to pass on for the same reason, and that is good: OrbStack 2.3.0 takes it, but converts it on the CPU, in its main thread,
for 120 to 240 ms a 4K picture, and all its windows wait. So KWin converts it, on the GPU.
In a window KWin 6.8 also paints its whole screen anew for every frame, unless its host takes any colour profile. `guest/kde/still.c` has it draw only
what changed.
An app handed over gets each of its few buffers back later, so one that draws for long falls behind; both desktops then paint for it (`guest/handover.h`).
`through.c` also tells KWin that raw video pictures (NV12, P010) need the driver's own colour conversion; without it they came out red.
It also fixes the margin at which KWin starts a picture before the Mac takes it (4 ms): the one KWin works out from OrbStack's answers left it 1 ms, and every third picture of a video came too late.

Frame rate: KWin follows the Mac display's rate and apps animate at it (Chrome: 48 fps on a 48 Hz display in Low Power
Mode). `vkcube`'s strict FIFO mode gets half of that; it is not a measure of Plasma.

## Bridges
A connection belongs to a machine: when another one is selected, or the machine stops, it is closed (keys, clipboard)
or restarted (camera, mic). Failures retry with growing pauses. Home, Permissions and Sharing say what each is doing
or why it can't, and the log has it too (`capture:`, `cmd capture:`, `clipboard:`).

Capture runs inside the Gnomac process (Swift static library, C API `gnomac_capture_*`), so macOS asks camera/mic
permission for Gnomac itself; the poller keeps it in line with the saved `camera=`/`mic=` setting while the machine
runs, so the CLI only changes the setting.

**Camera and microphone** (`guest/mac-media.c`, one process each): the machine's helper dials `host.orb.internal`, which OrbStack brings to the
Mac's 127.0.0.1, where Gnomac listens (port 5610) while one of the two is on. Nothing listens in the machine, nothing is reachable from the
network, and macOS's Local Network permission isn't needed for them. Every OrbStack machine and container can reach that port, so
both ends prove with an HMAC over two nonces that they know the token below; neither sends it. Tested on both sides
with the other one made up (`scripts/fakemac.py`).
- **No second clock.** The device leads PipeWire's graph: each block from the Mac starts the next step. So nothing drifts, and there is no reserve and
  no delay but the block itself (512 samples, 10.7 ms). OrbStack's sound card needs 2048 and has gaps when it doesn't lead: a WirePlumber rule
  asks for that on the card alone, and an app that joins the two gets both at the card's pace (the microphone is then resampled by a hair). A step
  waits for the one before: PipeWire would queue its sound, as delay that stays.
- **No codec.** NV12 as the Mac captured it, read from the socket into the app's buffer, some 41 MB/s while in use. It must be one block for both
  planes: Chrome looks at the first only, and shows black if there are two (what GStreamer's `pipewiresink` makes of NV12).
- **On demand:** the stream's own state says whether an app uses it: `1` / `0` to the Mac, and the device, its light or indicator, is on only then.
- If PipeWire goes away, or gives no answer for 3 to 6 s while an app uses the device, the helper ends, the Mac's device goes off with the connection, and systemd starts
  it again. That happens on every start of GNOME, which replaces the machine's PipeWire.

**Authentication** (`guest/sinkauth.py`, for the other bridges: `key-sink`, `clip-sink`, `passkey-sink`): their ports are reachable from
every OrbStack machine and container, and from other devices on the network unless OrbStack's "Expose ports to LAN" is off, so each connection first sends the token from `~/.config/gnomac/bridge.token`
(0600, made once, under a lock, and made again if it is ever empty; Gnomac reads it with `orbctl run` and remembers it until
a connection is refused), as one line within 5 s. The service answers `ok` once it can take
input (the key helper only after its RemoteDesktop session is up); Gnomac counts a connection as live only after
that, and gives Cmd back to macOS the moment the connection closes (key-sink closes it when the desktop ends). A newly authenticated client replaces the current
one, so a stale connection can't hold a bridge. `scripts/test_sinkauth.py` checks the handshake in CI.

**Clipboard** (KDE): copies are told apart by the pasteboard's change count and by `wl-paste --watch`, never by their
contents, so the same text copied again after a password is sent again and the password doesn't stay on the other side.
Each side ignores the one change report its own write causes. A new connection starts with the age of Plasma's
clipboard; the Mac's copy replaces it only when it is newer. Copies marked secret, and those over 10 MB, are not sent.
Images are converted off the main thread, which also serves the event tap. `scripts/test_clip_sink.py` checks the
machine's side in CI, `clip::tests` the Mac's.

## Releases, signing and notarization
`scripts/bundle.sh` → `scripts/sign.sh app` → `scripts/dmg.sh` → `scripts/sign.sh dmg`, driven by
`.github/workflows/release.yml` on a `v*` tag. Signing (hardened runtime; the app gets the camera and audio-input
entitlements) and notarization run only when their secrets exist; until then releases are signed with Gnomac's own certificate and users
allow them once in System Settings → Privacy & Security → Open Anyway. The same workflow bumps the Homebrew cask in `<owner>/homebrew-tap` when
`TAP_GITHUB_TOKEN` is set. Details: [docs/releasing.md](docs/releasing.md).

## Cmd capture

`src/keys.rs`: `Capture` is the decision table (what to swallow, which evdev keys to send), unit-tested without
macOS; `src/keys/tap.rs` is a session event tap (not the HID tap) on the main run loop, created only with the setting on
and Accessibility granted. It checks the front window when Cmd goes down (frontmost app is OrbStack's
`dev.kdrag0n.MacVirt.wayland-host`, its front window is the desktop's and covers a screen) and every half second. The title
comes from the window list, or from Accessibility when macOS withholds it (no Screen Recording permission). The helper
is connected as soon as the window is in front, full screen or not, so that the first Cmd chord isn't lost.
Control-Option-Command-F always passes: it is Gnomac's own full screen key. Keys go as
`"<evdev> <1|0>"` lines over TCP to `guest/key-sink.py`, which injects them with mutter's RemoteDesktop D-Bus API
(`NotifyKeyboardKeycode`) on gnome-shell's bus, or KWin's fake-input protocol, and releases held keys when the connection drops. A lone Cmd tap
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
