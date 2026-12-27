<p align="center"><img src="assets/banner.png" alt="Gnomac: a full Linux desktop on your Mac" width="860"></p>

# Gnomac

[![CI](https://github.com/sscarduzio/gnomac/actions/workflows/ci.yml/badge.svg)](https://github.com/sscarduzio/gnomac/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/sscarduzio/gnomac)](https://github.com/sscarduzio/gnomac/releases/latest)

A Mac app that gives you a full Linux desktop, GNOME or KDE Plasma, in one window, with [OrbStack](https://orbstack.dev) as the only backend.
Download the app; if OrbStack is missing it tells you to install it, then it creates a Fedora 45 machine from Fedora's official image, sets it up,
and opens GNOME. It also manages the machine, its files, snapshots and backups, and optional camera/mic bridges.

## Not a remote desktop

Remote desktops (RDP, VNC) compress the picture and send it as video. Gnomac doesn't: the Linux desktop arrives as
**one Wayland window on your Mac, drawn by the Mac's GPU**. The picture is never compressed and never crosses a network.

Some VM apps draw on the Mac's GPU too, among them UTM (with its GPU option on), Parallels and Underlay. What Gnomac adds is
the rest: GNOME or KDE set up with one click, and tied into your Mac.

| | Remote desktop (RDP, VNC) | VM app without GPU | VM app with GPU (UTM with the option on, Parallels, Underlay) | **Gnomac** |
|---|---|---|---|---|
| Picture | Compressed video | Drawn by the CPU | Drawn by the Mac's GPU | **Drawn by the Mac's GPU: zink → Vulkan (Venus) → Metal** |
| Setup | A second machine | Usually an ISO to install | From one click to an ISO to install | **One click, once OrbStack is there** |
| Resize, full screen | Depends on the client | Guest tools | Varies | **The desktop follows the Mac window, live** |
| Camera, mic, sound | Re-encoded | Basic | Varies | **Uncompressed; late camera pictures are dropped, so it doesn't fall behind** |
| Mac integration | Depends on the client | Basic | Varies | **Clipboard, phone passkeys, Chrome import, your Mac home at the same path** |
| Start | Connect | Boot a VM | Boot a VM | **About 2 seconds, once the Linux machine runs** |

What that gives you: animations at the rate of your Mac's screen, text as sharp as any Mac app,
GNOME Shell and GTK 4 apps on real hardware acceleration, in a 2 MB native AppKit app that only
orchestrates. Check it yourself in a GNOME terminal (it prints the GPU driver GNOME Shell has loaded):

```bash
grep -om1 libvulkan_virtio.so /proc/$(pgrep -ox gnome-shell)/maps
```

The pieces that make it work are OrbStack 2.3's GPU and Linux GUI app support, GNOME Shell's devkit mode, and
Gnomac's fixes on top (a Vulkan layer for a GPU bug that left GNOME without text, a patched viewer for smooth drawing and
real full screen, Cmd as Super). [ARCHITECTURE.md](ARCHITECTURE.md) has the full path; [Known limits](#known-limits-orbstack) are listed honestly below.

## Requirements
- Apple Silicon Mac, macOS 15 or newer (OrbStack 2.3 needs it)
- OrbStack 2.3.0 or newer (first version with GPU and Linux GUI apps). The app never installs it for you. OrbStack is free for
  personal use; at work it needs a [paid licence](https://orbstack.dev/pricing).
- About 6 GB of disk for the machine

## Install
- **DMG:** download `Gnomac-<version>.dmg` from [Releases](https://github.com/sscarduzio/gnomac/releases/latest)
  and drag Gnomac to Applications.
- **Homebrew:** `brew install --cask sscarduzio/tap/gnomac`

Releases are not signed with an Apple Developer ID yet, so macOS blocks the first launch ("Apple could not verify…").
Open it once, then go to System Settings → Privacy & Security and click **Open Anyway**; after that it opens normally.

## Use
Open `Gnomac.app` and click **Set Up GNOME** (about 5–10 minutes the first time, mostly package downloads), then
**Launch GNOME**. A menu-bar item launches and closes the desktop, updates the system and toggles the bridges.

![Gnomac](docs/screenshots/settings-home.png)

**[User guide with screenshots of every page →](docs/guide.md)**

![GNOME on the Mac](docs/screenshots/gnome-desktop.png)

In GNOME: tap **Option** for the overview (OrbStack never passes Cmd alone to Linux); ⌘+key arrives as Ctrl+key.
Your Mac home is at the same path inside Linux ("Mac Home" in Files); the Linux files are at `~/OrbStack/<machine>` on the Mac.

| Page | Settings |
|---|---|
| Home | Launch / Show GNOME; **Immersive Mode** (the desktop opens in macOS full screen), **Mac Keyboard Layout** (Linux uses the Mac variant of the Mac's layout, e.g. `fi+mac`), **Dark Style**, **Resources** (CPU, memory, disk limit) |
| Apps | Tick what you want, untick what you don't, and click once. Google Chrome (Google's arm64 repo), Telegram (Telegram Desktop from Flathub), WhatsApp (WhatsApp Web in a Chrome window of its own: there is no WhatsApp for Linux) and T3 Code (official AppImage, checksum-pinned). Below them the coding agents: Claude Code, Codex, OpenCode, Oh My Pi and Antigravity CLI, each from its maker, some with a desktop app as a separate choice. Everything else from Software or Discover inside Linux, with no password |
| Import | From this Mac: a Chrome profile, T3 Code settings, SSH keys and hosts (linked), GitHub sign-in |
| Permissions | Mac camera and microphone bridges (macOS asks Gnomac once; the camera light and mic indicator come on only while a Linux app uses them; the setting is remembered), phone passkeys for Linux Chrome over the Mac's Bluetooth (off at first), the Mac's Local Network permission (the camera, microphone, clipboard and Cmd keys need it), sound, the no-Linux-passwords trust model |
| Sharing | Clipboard (KDE Plasma), Mac home inside Linux, Linux files in Finder |
| Network | `<machine>.orb.local` hostname and address |
| Machine | Start/Stop, Close GNOME, Resources, snapshots (take/restore), full backup export, Repair (reruns setup), Delete |
| Startup | Open Gnomac at login (a LaunchAgent written only when you turn it on), launch GNOME when Gnomac opens, GNOME starts with the machine |

Settings apply live in the running GNOME (Immersive Mode at the next launch; resources at the next machine start).
The same from a terminal: `gnomac set immersive|keyboard|cmd-capture|dark|large-text|clipboard|autostart|launch-on-open|update-check on|off`, and
`gnomac help` for the rest.

### KDE Plasma instead of GNOME
Home → Quick Settings → **Desktop** switches between GNOME and KDE Plasma (`gnomac setup --desktop kde` in a terminal).
Each desktop has its own machine (`gnome` and `gnomac-kde`, or the ones you name), so switching never touches the other
one, and Gnomac refuses to set up a machine for a second desktop: pick KDE Plasma, then click **Set Up**. The app's other features work the same: Cmd as Super, dark style, large text, the Mac's
keyboard layout, Mac folders, camera and mic, apps and imports, snapshots, updates, full screen, and Shut Down /
Restart from Plasma's menu. Several KDE machines can be open at once: each window is named after its machine.

Known limits on KDE Plasma:
- Without the Accessibility permission, Immersive Mode uses KWin's full screen, which leaves a title strip at the top.
- Closing Plasma while the Mac's screen sleeps takes a few seconds longer: Plasma's panel waits for a frame.
- Plasma's on-screen keyboard is off: it made every close take 15 seconds. To use it, choose it in System Settings → Virtual Keyboard.
- While its window can't be seen (covered, minimized, on another Space, the Mac locked), Plasma draws nothing: what a web page does with each picture, such as an animation,
  waits until you look again. Calls and other sound, downloads and timers go on. (Drawing on would fill the Mac's graphics memory with several GB.)

**Clipboard:** KWin doesn't pass the Mac's clipboard on, so Gnomac does while its app is running: text and PNG images up
to 10 MB, both ways. The Mac's clipboard is read only while a Linux window is in front, and copies marked as secret by a
password manager are not sent. After a reconnect the newer copy wins. Turn it off in Sharing → **Share Clipboard**.

### Cmd as Super in full screen

OrbStack doesn't pass Cmd to Linux, and macOS keeps Cmd-Tab, Cmd-Space and Mission Control for itself. With
**Cmd as Super in Full Screen** on (Home page, on by default) and Gnomac allowed in System Settings → Privacy &
Security → **Accessibility**, Gnomac takes Cmd chords while GNOME's window is frontmost *and* full screen, and sends
them to GNOME as Super: Cmd-Tab switches GNOME windows, Cmd-Space types Super-Space, a lone Cmd tap opens the
overview. Keys without Cmd keep going through OrbStack.

- **Control-Option-Esc** hands Cmd back to macOS until GNOME leaves the front.
- Capture stops the moment another app, an alert or the windowed GNOME is in front, and GNOME gets key-ups for
  anything still held.
- **Gnomac is on in the Accessibility list, but still says "Waiting for you to allow Gnomac":** the entry belongs to a copy with
  another signature (Gnomac 0.1.2, or one you built yourself). Turning it off and on doesn't help: select Gnomac there, remove
  it with **−**, then add the app again with **+**. Or run `tccutil reset Accessibility dev.gnomac.app` and allow it when asked.
- Gnomac needs the Accessibility permission for this (an event tap). It never records or logs which keys you press;
  its log only says when capture starts and stops. Turning the switch off, or removing the permission, stops it.
- Keys reach GNOME through a small helper in the machine (`mac-keys`, TCP 5602). It, KDE's clipboard helper (TCP 5603) and the passkey helper (TCP 5604), accept only clients presenting a token kept in the machine
  (`~/.config/gnomac/bridge.token`, mode 600), since other machines and containers can reach
  those ports, and so can other devices on your network unless you turn off **Expose ports to LAN** in OrbStack's Machines settings.
  The camera and microphone use no such port. Gnomac takes Cmd from macOS only after the helper confirms GNOME can receive keys, and gives it back
  as soon as the connection drops.

**Updates** go through **Update System** in the menu-bar item (or `gnomac update`): it takes a `pre-update-…` snapshot
(the last two are kept), runs `dnf upgrade` and `flatpak update` in the machine, then rechecks setup, which rebuilds
the viewer for a new mutter. The older snapshots go only after all of that worked. If it fails, the error names the snapshot to restore. A mutter updated some
other way shows in the status, and the main button rebuilds the viewer. GNOME Software installs apps but shows no updates: its "Restart & Update" needs a
reboot that GNOME's devkit mode can't do, and its Fedora upgrade offer isn't tested with Gnomac yet (`dnf upgrade`
stays on the same Fedora release).

### Import from Mac Chrome

**Import → Chrome Profile** (or `gnomac chrome-import [PROFILE]`) copies a Mac Chrome profile's cookies
(sign-ins to most sites), saved passwords, bookmarks and history into Chrome in Linux, so you don't sign in again there.
**Google accounts are not copied**: Google signs you out everywhere, on the Mac too, when one sign-in is used on two systems. Sign in to
Google once in Linux; an import leaves that sign-in alone. Signing in to Chrome there also brings synced passwords and bookmarks.
Quit Chrome in GNOME first; Mac Chrome can stay open. macOS first asks whether Gnomac may access data from
other apps (or turn Gnomac on under Privacy & Security → Full Disk Access), then whether it may use Chrome's key from your
Keychain. Gnomac decrypts each secret with it and re-encrypts it with Linux Chrome's built-in key in memory, and
sends it into the machine over orbctl's pipe; nothing decrypted is written on the Mac. Inside Linux those secrets
are then protected only by the machine's file permissions. Replaced files are kept as `*.before-import`. Sites
that tie a sign-in to the device (banks, for example) still ask you to sign in. Passwords
and bookmarks saved to a Google Account come along too, into the Linux profile's own; one that is in both places is taken from the profile. Secrets
Gnomac can't decrypt (Chrome 158+ "v11", in profiles kept outside Chrome's usual folder) are left out, and the result says how many.

Every import ends within a few minutes, with the result or the reason it failed under its row on the Import page.

### Full screen

**Control-Option-Command-F** (or **Full Screen** in the menu-bar item, or `gnomac fullscreen`) switches the GNOME
window in and out of macOS full screen, live, in its own Space; so does the ⛶ button in the GNOME window's
title bar. Gnomac does this through Accessibility (OrbStack's own full screen leaves a see-through title strip). OrbStack's
window has no full screen command of its own, so without the Accessibility permission Gnomac asks for it instead.
GNOME's screen follows the window: on a 14-inch MacBook Pro it is 3600×2260 at 2× in
full screen and the window's size otherwise. Immersive Mode opens GNOME maximized, and in full screen when Gnomac
has Accessibility. In full screen the title bar is hidden; Gnomac's menu-bar item, the "Gnomac Settings" launcher and the
Quick Settings button stay available.

macOS still shows a few things over a full-screen app. These are your Mac's settings; Gnomac doesn't change them:

- **Menu bar** slides down when the pointer pushes against the top edge. Keep System Settings → Control Center →
  *Automatically hide and show the menu bar* on **In Full Screen Only** (the default): **Never** keeps it on screen
  over GNOME's top bar.
- **Dock** appears when the pointer reaches its edge. Putting it on the left or right (Desktop & Dock → Position on
  screen) keeps it away from GNOME's dash at the bottom.
- **Hot corners** (Desktop & Dock → Hot Corners…) fire in full screen too; GNOME has its own top-left hot corner.
- **Cmd** belongs to macOS unless you turn on Cmd capture (above).
- The **camera notch** strip stays black: OrbStack keeps full-screen windows below it
  ([orbstack/orbstack#2854](https://github.com/orbstack/orbstack/issues/2854)).

The machine is called `gnome` (KDE Plasma's: `gnomac-kde`). To use another one, set `machine.gnome=<name>` or
`machine.kde=<name>` in `~/Library/Application Support/gnomac/settings` (and `machine=`, the selected desktop's), or
`GNOMAC_MACHINE=<name>` for one command.

### Power Off, Restart, Log Out, and Gnomac's settings from GNOME

GNOME's power menu works: **Power Off** stops the machine (Gnomac shows it stopped), **Restart** reboots it and
GNOME comes back by itself, **Log Out** closes GNOME and leaves the machine running. GNOME's own confirm dialog asks
first; Suspend isn't offered. **Gnomac Settings** (in Activities, and a button in Quick Settings) brings Gnomac's
window to the front on the Mac; so does the ⚙ button in the GNOME window's title bar, next to ⛶ for full screen
(OrbStack does not show the viewer's own pop-up menus, so these are buttons). Links work too, from GNOME or the Mac: `gnomac://settings`,
`gnomac://settings/machine` (any page), `gnomac://fullscreen`, `gnomac://update` (asks first).

### Where the machine comes from

Gnomac targets one Fedora release for new machines (45 today). It creates the machine from OrbStack's catalog
(`orb create fedora:45`) when the catalog has that release. When the catalog lags behind a new Fedora, it builds the
machine from Fedora's official image instead (`registry.fedoraproject.org/fedora:45`, pulled with the Docker engine
that comes with OrbStack): it adds what a machine needs to boot (systemd, networking on eth0, your user with
passwordless sudo, OrbStack's DNS and shell hooks), packs it in OrbStack's machine format and imports it. Either way,
it checks the new machine has network, DNS and sudo before setup goes on; if that fails, Gnomac says so and leaves
the machine for you to inspect.

Machines you already have (for example a Fedora 44 one) are used as they are: Gnomac never upgrades or replaces them.
Setup refuses a Fedora release it hasn't been tested on (today 44 and 45), so a future Fedora 46 machine isn't set
up blind.

### Omarchy (experimental)
**Desktop** also offers [Omarchy](https://omarchy.org), a tiling desktop on Arch Linux (`gnomac setup --desktop omarchy`; its machine is `gnomac-omarchy`).
It is Omarchy itself, from its own packages, unchanged. Cmd as Super, the shared clipboard, camera and mic, phone passkeys, Mac folders, sound, full
screen, snapshots, updates (Omarchy's own), and its menu's Restart, Log Out and Shut Down work.

Different from the other two:
- Omarchy has its own installer (its menu → Install), so Gnomac's Apps page installs nothing there. Themes, dark style and text size are Omarchy's too.
- It never locks: Omarchy's lock screen and screensaver are off, as the Mac locks itself.
- Its menu is Cmd+Space in full screen. In a window that is the Mac's Spotlight: click the menu at the left end of Omarchy's bar.
- Wi-Fi, Bluetooth and battery are the Mac's: Omarchy's own panels for them have nothing to show.

## What setup does inside the machine
Everything is in [`guest/steps.sh`](guest/steps.sh), one `check_`/`apply_` pair per step:
- GNOME Shell in `--devkit` mode, shown on the Mac by OrbStack as one window; a systemd user unit with linger
  starts it at boot. It stops Fedora's own PipeWire while GNOME runs and uses its own.
- A Vulkan layer that hides 8-bit index buffers on OrbStack's GPU, which draws nothing with them
  ([orbstack/orbstack#2851](https://github.com/orbstack/orbstack/issues/2851)); without it GNOME Shell shows no text.
  In Plasma it also keeps KWin from using 10-bit color, which OrbStack shows with red and blue swapped.
- A patched `mutter-devkit` viewer (built in the machine from Fedora's source RPM): the rate of the Mac's screen instead of 0 Hz, which
  fixes seconds of input lag in GTK 4.24 apps, and a window title per machine. Bind-mounted in a private mount
  namespace; the package itself is untouched.
- **The Mac is the security boundary.** The machine belongs to one Mac user, who already has passwordless sudo in
  it, so nothing inside asks for a Linux password: polkit allows every action for that user (GNOME Software
  installs RPMs, Settings changes system settings), the login keyring has no password (Chrome and other apps never
  prompt), and GNOME never locks, blanks the screen or sleeps, and has no user switching (lock the Mac instead). These are
  locked system dconf defaults (`/etc/dconf/db/local.d/00-gnomac`), so Settings can't turn them back on.
- NetworkManager off, so apps see the network as online.
- rtkit without its self-imposed process limit: OrbStack machines share one kernel, so with two Fedora machines
  running, the second rtkit could not start and GNOME took two minutes to appear.
- Flatpak with Flathub, plus the machine's Venus Vulkan driver for Flatpak apps (Flathub's arm64 runtime has none). Apps get their texts in English and
  the Mac's languages (all languages would be another 820 MB); for others, `flatpak config --user --set languages "en;de"` and `flatpak update`.
- Fedora's list of where IP addresses are is removed (145 MB; only `ipcalc --geo-info` reads it).
- Overlay key on Option.
- PipeWire quantum 2048 (OrbStack's sound card crackles below that) and new outputs at 100% volume.
- The startup work gnome-session would do (GNOME runs without it): gnome-settings-daemon's plugins, so custom
  keyboard shortcuts, media and volume keys work; the accessibility registry; and apps in `~/.config/autostart` (and
  `/etc/xdg/autostart`) start at login. `gdm` (installed with GNOME Shell) is turned off: GNOME is not started
  from a login screen here.
- `wl-clipboard` (`wl-copy`/`wl-paste`), so terminal apps reach the clipboard.
- Gnomac's wallpaper as the default, light and dark, following Dark Style. It is never set over one you chose, and both
  desktops' own wallpaper settings offer it.
- Files: Downloads and Documents are the Mac's `~/Downloads` and `~/Documents` (browsers save where you expect),
  plus a "Mac Home" bookmark.

### After updating Gnomac
A new Gnomac version may change setup. When Gnomac opens and the running machine was last set up by another version
(recorded in the machine), it
asks once per launch whether to update it: **Update Now** runs only the steps that changed (each step records a
version plus a hash of the code and files it uses), usually in seconds, then restarts the desktop if it was open and a step needs it; **Later** leaves the
machine as it is. Settings → Machine shows "*n* of *m* setup steps current"; **Repair** (or `gnomac setup`) and
**Update System** bring it up to date any time (after `gnomac setup`, close and reopen GNOME).

<img src="docs/screenshots/setup-upgrade-prompt.png" alt="Update the GNOME machine prompt" width="260">

### New versions
Once a day Gnomac asks GitHub's public releases API whether a newer version exists (anonymous; nothing about you is
sent) and shows "Gnomac X is available" with a Download button in Settings → Startup. Turn off **Check for New
Versions** there to stop the request.

## Build
```bash
cargo test
```
```bash
./scripts/bundle.sh
```
That builds `dist/Gnomac.app` (ad-hoc signed without the project's key); `scripts/dmg.sh` makes the DMG (`brew install create-dmg` for the
Finder layout). The CLI is the same binary: `Gnomac.app/Contents/MacOS/Gnomac help` lists `status`, `setup`, `open`,
`close`, `set`, snapshots, export, bridges. `scripts/make-icon.sh` regenerates the icons from `assets/logo.svg` and `assets/logo-christmas.svg`.

Releases: push a `v*` tag matching `Cargo.toml`; the workflow builds, (optionally) signs and notarizes, publishes
the DMG and updates the Homebrew cask. See [docs/releasing.md](docs/releasing.md).

## Known limits (OrbStack)
- Cmd alone never reaches Linux; Cmd+key arrives as Ctrl+key.
- While you work in a Linux window, macOS's own shortcuts can be off, and Apple menu → Lock Screen then does nothing (seen with OrbStack 2.3.0). Gnomac makes
  Control-Command-Q lock the Mac there while it runs; or switch to a Mac app first.
- A covered GNOME window is throttled to 1 frame/s by OrbStack.
- What the Mac creates, changes or deletes in a shared folder (Downloads, Documents, Mac Home) is there at once, but Linux isn't told: an open Files or Dolphin window
  shows it after a reload (F5).
- Machines share one sound card. If two desktops start in the same second, one may have no sound until it is reopened.
- OrbStack doesn't pass the Mac's built-in camera to Linux, hence the bridges. Gnomac hides OrbStack's own microphone, so that Mac Microphone off means off. No Bluetooth in Linux either: only passkey sign-in with a phone works, in Google Chrome.

More: [ARCHITECTURE.md](ARCHITECTURE.md), [docs/e2e.md](docs/e2e.md).

## Credits
Gnomac is glue around these open-source projects:
- [GNOME Shell and mutter](https://gitlab.gnome.org/GNOME/mutter): the desktop itself; Gnomac patches mutter's devkit viewer
- [Mesa](https://www.mesa3d.org): zink (OpenGL on Vulkan) and the Venus virtio-gpu Vulkan driver
- [Fedora](https://fedoraproject.org): the Linux distribution in the machine
- [Omarchy](https://omarchy.org), [Hyprland](https://hypr.land) and [Arch Linux ARM](https://archlinuxarm.org): the experimental third desktop
- [PipeWire](https://pipewire.org): sound, and the Mac camera and mic as Linux devices
- [GStreamer](https://gstreamer.freedesktop.org): decodes the camera frames
- [Flatpak and Flathub](https://flathub.org): apps
- [objc2](https://github.com/madsmtm/objc2): Rust bindings to AppKit for the Mac app

The idea of a small Mac app that sets up and opens a whole Linux desktop in one click comes from
[Try Omarchy](https://github.com/omacom/try-omarchy), which does it for Omarchy in a QEMU VM.
[OrbStack](https://orbstack.dev), the backend, is not open source.

## License
GPL-2.0-or-later (see [LICENSE](LICENSE)), matching mutter, whose patched viewer source is part of this repo.
