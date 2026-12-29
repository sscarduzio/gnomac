<p align="center"><img src="assets/banner.png" alt="Gnomac: a full Linux desktop on your Mac" width="860"></p>

# Gnomac

[![CI](https://github.com/sscarduzio/gnomac/actions/workflows/ci.yml/badge.svg)](https://github.com/sscarduzio/gnomac/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/sscarduzio/gnomac)](https://github.com/sscarduzio/gnomac/releases/latest)

A Mac app that gives you a full Linux desktop, GNOME or KDE Plasma, in one window. Download the app and click once: it downloads Fedora 45
from Fedora, sets it up and opens the desktop. Everything that runs Linux is inside the app; nothing else has to be installed.
It also takes care of updates, snapshots, apps, and the Mac's camera and microphone in Linux.

## Not a remote desktop

Remote desktops (RDP, VNC) compress the picture and send it as video. Gnomac doesn't: Linux draws **on the Mac's GPU**, and the memory it drew
into is what the Mac window shows. The picture is never compressed and never crosses a network.

Some VM apps draw on the Mac's GPU too, among them UTM (with its GPU option on), Parallels and Underlay. What Gnomac adds is
the rest: GNOME or KDE set up with one click, and tied into your Mac.

| | Remote desktop (RDP, VNC) | VM app without GPU | VM app with GPU (UTM with the option on, Parallels, Underlay) | **Gnomac** |
|---|---|---|---|---|
| Picture | Compressed video | Drawn by the CPU | Drawn by the Mac's GPU | **Drawn by the Mac's GPU: zink → Vulkan (Venus) → Metal** |
| Setup | A second machine | Usually an ISO to install | From one click to an ISO to install | **One click** |
| Resize, full screen | Depends on the client | Guest tools | Varies | **The desktop follows the Mac window** |
| Camera, mic, sound | Re-encoded | Basic | Varies | **Yes; camera and microphone are on only while a Linux program uses them** |
| Mac integration | Depends on the client | Basic | Varies | **Clipboard, phone passkeys, Chrome import, a shared folder, Linux's servers on the Mac's `localhost`** |
| Start | Connect | Boot a VM | Boot a VM | **Boots Linux: KDE is there in about 11 seconds (M1 Max)** |

Linux is a virtual machine of its own, on [libkrun](https://github.com/libkrun/libkrun), with its own kernel and SELinux on.
[ARCHITECTURE.md](ARCHITECTURE.md) has the full path; [Known limits](#known-limits) are listed honestly below.

## Requirements
- Apple Silicon Mac, macOS 27 or newer
- 10 GB of free disk for the setup. KDE Plasma then takes about 5 GB, more with the apps you add
- For the first setup, about 1.8 GB to download

## Install
- **DMG:** download `Gnomac-<version>.dmg` from [Releases](https://github.com/sscarduzio/gnomac/releases/latest)
  and drag Gnomac to Applications.
- **Homebrew:** `brew install --cask sscarduzio/tap/gnomac`

Releases are not signed with an Apple Developer ID yet, so macOS blocks the first launch ("Apple could not verify…").
Open it once, then go to System Settings → Privacy & Security and click **Open Anyway**; after that it opens normally.

## Use
Open `Gnomac.app`, click **Set Up Linux…**, choose KDE Plasma or GNOME, and wait (KDE Plasma took 6 to 9 minutes on an M1 Max, mostly downloads). From then on
**Open** starts it. The window lists all your Linux machines; a menu-bar item opens them, shuts Linux down and updates it.

![Gnomac](docs/screenshots/settings-home.png)

**[User guide with screenshots of every page →](docs/guide.md)**

![GNOME on the Mac](docs/screenshots/gnome-desktop.png)

**Cmd is Linux's Super key.** In a window macOS keeps a few shortcuts for itself, such as Cmd-Tab and Cmd-Space. In full screen they go to Linux too, if you turn
Gnomac on in System Settings → Privacy & Security → **Accessibility** (it offers that once, the first time you enter full screen). Three stay the Mac's: Control-Cmd-Q (lock),
Control-Option-Cmd-F (full screen) and Cmd-Option-Esc (force quit). **Control-Option-Esc** gives all of them back to the Mac until you leave the window.
Without that permission, or in a window, **Option as the Super Key** does it as well: the left Option key is then Super, and Cmd is Alt.
Gnomac only asks macOS to leave its shortcuts alone meanwhile; it doesn't see keys typed in other programs. If it is on in that list and still not allowed, remove
it there with **−** and add it again. Copy and paste in Linux programs are Ctrl+C and Ctrl+V, as on any Linux.

**Files:** the folder `~/Gnomac` on the Mac is in Linux too, at the same path ("Gnomac on the Mac" in the file manager). It is the only folder of the Mac that
Linux sees. Linux's own files are in its disk, in `~/Library/Application Support/Gnomac/machines/<machine>/` on the Mac.

**Closing the window shuts Linux down.** Programs with unsaved work ask first, and Cancel keeps everything open.
The desktop's own power menu works too: **Restart** brings Linux back in a new window after about 15 seconds, **Shut Down** closes the window.

| Page | Settings |
|---|---|
| **Machines** | All Linux machines on this Mac: open one, go into its settings, add, rename, shut down or delete |
| **General** | Open Gnomac at login (a LaunchAgent written only when you turn it on), open the machine used last when Gnomac opens, check for new versions, macOS's permissions |
| *In a machine:* Home | Open / show the desktop; **Immersive Mode** (it opens in macOS full screen), **Mac Keyboard Layout** (Linux types what the Mac types, key for key, and follows when another layout is chosen; the right Option key types the symbols, the left one is Alt), **Dark Style**, **Resources** (CPU, memory, size of the disk) |
| Apps | Tick what you want, untick what you don't, and click once. Google Chrome (Google's arm64 repo), Telegram (Telegram Desktop from Flathub), WhatsApp (WhatsApp Web in a Chrome window of its own: there is no WhatsApp for Linux) and T3 Code (official AppImage, checksum-pinned). Below them the coding agents: Claude Code, Codex, OpenCode, Oh My Pi and Antigravity CLI, each from its maker, some with a desktop app as a separate choice. Everything else from Software or Discover inside Linux, with no password |
| Import | From this Mac: a Chrome profile, T3 Code settings, SSH keys and hosts, GitHub sign-in |
| Permissions | The Mac's camera and microphone in Linux (off at first; macOS asks once for each; they are on only while a Linux program uses them), the Mac's shortcuts in full screen (on, once macOS allows it), Option as the Super key (off at first), phone passkeys for Linux Chrome over the Mac's Bluetooth (off at first), sound, no passwords in Linux |
| Sharing | Clipboard, the shared folder |
| Network | How to reach Linux's servers from the Mac |
| System | Name, Shut Down, Resources, snapshots (take/restore), Repair (reruns setup), Delete |

Dark Style and the keyboard layout apply at once; Immersive Mode, the clipboard switch and Resources the next time Linux starts.
The same from a terminal: `gnomac set immersive|keyboard|dark|large-text|clipboard|launch-on-open|update-check on|off`, and `gnomac help` for the rest.

### Several machines
**New…** in the list sets up one more Linux, with any desktop; two of the same kind are fine. Each has its own disk, apps and settings, and nothing one does touches another.
A new one starts with the settings of the machine you used last. In a terminal: `gnomac machines` lists them, `gnomac --machine NAME COMMAND` is about one of them,
and `gnomac --machine "Work" setup --desktop gnome` sets up a new one. Without `--machine`, commands are about the machine used last.

Several can run at once, each in its own window. The Mac's clipboard goes to the one in front; the camera and the microphone can be used in all of them.
If they could take more memory than the Mac has to spare, Gnomac asks before it opens another.

### Clipboard
Text and pictures you copy on one side paste on the other, up to 10 MB. The Mac's clipboard is read only while Linux's window is in front. Copies that a password manager marks as secret stay on the Mac.
Turn it off in Sharing → **Share Clipboard**.

### Linux's servers on the Mac
A server on port 3000 in Linux is at `http://localhost:3000` on the Mac, by itself, for as long as it runs. Other devices on your network can't reach it.
A port the Mac (or another machine) already uses stays theirs, and Linux shows a message. In Linux, the Mac's own servers are at `host.docker.internal`.
Linux uses the Mac's connection, with its VPN and name servers.

### Updates
**Update System** in the menu-bar item (or `gnomac update`) shuts Linux down, takes a `pre-update-…` snapshot
(the last two are kept), starts Linux again, runs `dnf upgrade` and `flatpak update` there, then rechecks setup. The older snapshots go only
after all of that worked. If it fails, the error names the snapshot to restore. It stays on the same Fedora release.

### Import from Mac Chrome

**Import → Chrome Profile** (or `gnomac chrome-import [PROFILE]`) copies a Mac Chrome profile's cookies
(sign-ins to most sites), saved passwords, bookmarks and history into Chrome in Linux, so you don't sign in again there.
**Google accounts are not copied**: Google signs you out everywhere, on the Mac too, when one sign-in is used on two systems. Sign in to
Google once in Linux; an import leaves that sign-in alone. Signing in to Chrome there also brings synced passwords and bookmarks.
Quit Chrome in Linux first; Mac Chrome can stay open. macOS first asks whether Gnomac may access data from
other apps (or turn Gnomac on under Privacy & Security → Full Disk Access), then whether it may use Chrome's key from your
Keychain. Gnomac decrypts each secret with it and re-encrypts it with Linux Chrome's built-in key in memory, and
sends it to Linux over ssh; nothing decrypted is written on the Mac. Inside Linux those secrets
are then protected only by Linux's file permissions. Replaced files are kept as `*.before-import`. Sites
that tie a sign-in to the device (banks, for example) still ask you to sign in. Passwords
and bookmarks saved to a Google Account come along too, into the Linux profile's own; one that is in both places is taken from the profile. Secrets
Gnomac can't decrypt (Chrome 158+ "v11", in profiles kept outside Chrome's usual folder) are left out, and the result says how many.

Every import ends within a few minutes, with the result or the reason it failed under its row on the Import page.

### Full screen
**Control-Option-Command-F** (or **Full Screen** in the menu-bar item, or `gnomac fullscreen`) switches the window
in and out of macOS full screen, in its own Space. Linux's screen takes the size of the window. Gnomac needs no permission for it.

macOS still shows a few things over a full-screen app. These are your Mac's settings; Gnomac doesn't change them:

- **Menu bar** slides down when the pointer pushes against the top edge. Keep System Settings → Control Center →
  *Automatically hide and show the menu bar* on **In Full Screen Only** (the default): **Never** keeps it on screen.
- **Dock** appears when the pointer reaches its edge. Desktop & Dock → Position on screen puts it on another side.
- **Hot corners** (Desktop & Dock → Hot Corners…) fire in full screen too.

### Names and folders
A machine's name can be changed at any time. Its folder keeps its name (`gnomac-kde`, `gnome`, then `gnomac-kde-2`...), and nothing in Linux changes. Its settings are in the
folder, in `machine.json`.

Links open Gnomac's pages from the Mac: `gnomac://machines`, `gnomac://settings` and `gnomac://settings/system` (any page), `gnomac://fullscreen`, `gnomac://update` (asks first). They are about the machine used last;
*Gnomac Settings* inside Linux (in the launcher; in Omarchy also in its menu, under Setup) and the gear in the title bar of its window open the settings of that Linux.

### Where Linux comes from
Gnomac downloads Fedora's official image for virtual machines (Fedora 45 today, 570 MB) from Fedora, checks it against the checksum that
is part of the app, and makes the machine's disk from it. The disk can grow to 100 GB and takes only what is in it.

**Machines from Gnomac 0.3 and older are in OrbStack.** This version doesn't open, change or delete them: it sets up a new one. OrbStack isn't needed any more.

### Omarchy
**New…** also lists [Omarchy](https://omarchy.org), an experiment. Gnomac installs it unchanged from Omarchy's own servers (its stable channel, some 3 GB), with the steps
of Omarchy's own installer, in a machine of its own. Two things differ from that installer: the disk isn't encrypted (the Mac's is, with FileVault), and there is no lock
screen (the Mac has one). Cmd is Omarchy's Super key; as Cmd-Space is Spotlight's in a window, Omarchy's menu also opens with Option-Space. Apps come from Omarchy's own menu, and *Update System* runs its own update.

## What setup does inside the machine
Everything is in [`guest/steps.sh`](guest/steps.sh), one `check_`/`apply_` pair per step:
- The desktop's packages from Fedora, fonts for every language, and Firefox.
- The drivers for the Mac's GPU, sound and video chip, the Mac's network, and the Mac's camera as a USB webcam.
- For KDE, a small library that starts each picture at the right moment. If it doesn't fit KWin, KWin starts without it.
- **The Mac is the security boundary.** Linux belongs to one Mac user, who already has passwordless sudo in
  it, so nothing inside asks for a Linux password: polkit allows every action for that user (the app store
  installs packages, settings change the system), and the login keyring has no password (Chrome and other apps never
  prompt). The desktop never locks or sleeps (lock the Mac instead). SELinux stays on.
- Flatpak with Flathub, plus the Vulkan driver for Flatpak apps (Flathub's arm64 runtime has none). Apps get their texts in English and
  the Mac's languages (all languages would be another 820 MB); for others, `flatpak config --user --set languages "en;de"` and `flatpak update`.
- Fedora's list of where IP addresses are is removed (145 MB; only `ipcalc --geo-info` reads it).
- New sound outputs at 100% volume.
- `wl-clipboard` (`wl-copy`/`wl-paste`), so terminal apps reach the clipboard.
- Gnomac's wallpaper as the default, light and dark, following Dark Style. It is never set over one you chose, and both
  desktops' own wallpaper settings offer it.
- The shared folder in the file manager's sidebar. Downloads and Documents are Linux's own.

### After updating Gnomac
A new Gnomac version may change setup. When Gnomac opens and the running machine was last set up by another version
(recorded in the machine), it
asks once per launch whether to update it: **Update Now** runs only the steps that changed (each step records a
version plus a hash of the code and files it uses), usually in seconds, and says so if Linux has to restart for them; **Later** leaves the
machine as it is. System, in the machine, shows "*n* of *m* setup steps current"; **Repair** (or `gnomac setup`) and
**Update System** bring it up to date any time.

<img src="docs/screenshots/setup-upgrade-prompt.png" alt="Update the GNOME machine prompt" width="260">

### New versions
Once a day Gnomac asks GitHub's public releases API whether a newer version exists (anonymous; nothing about you is
sent) and shows "Gnomac X is available" with a Download button in Machines → General. Turn off **Check for New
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
`close`, `set`, imports, snapshots. `scripts/make-icon.sh` regenerates the icons from `assets/logo.svg` and `assets/logo-christmas.svg`.

Releases: push a `v*` tag matching `Cargo.toml`; the workflow builds, (optionally) signs and notarizes, publishes
the DMG and updates the Homebrew cask. See [docs/releasing.md](docs/releasing.md).

## Known limits
- Fedora's Chromium decodes video on the processor; Firefox and Google Chrome use the Mac's video chip (VP9, H.264).
- Ports under 1024, and those of containers started as root, don't appear on the Mac's `localhost` (use `podman` without `sudo`).
- No IPv6 to the outside.
- Linux sees only `~/Gnomac`, no other folder of the Mac.
- No Bluetooth in Linux: only passkey sign-in with a phone works, in Google Chrome.
- After "Cancel" in a program that asks about unsaved work, closing the window again within 30 seconds brings the Mac's own question, whether to shut Linux down anyway.

More: [ARCHITECTURE.md](ARCHITECTURE.md), [docs/e2e.md](docs/e2e.md).

## Credits
Gnomac is glue around these open-source projects:
- [GNOME](https://www.gnome.org) and [KDE Plasma](https://kde.org/plasma-desktop/): the desktops themselves
- [libkrun](https://github.com/libkrun/libkrun): runs Linux on the Mac; [gvproxy](https://github.com/containers/gvisor-tap-vsock): its network. Both changed for Gnomac
- [virglrenderer](https://gitlab.freedesktop.org/virgl/virglrenderer) and [Mesa](https://www.mesa3d.org): from Linux's OpenGL and Vulkan (zink, Venus) to the Mac's Metal (KosmicKrisp)
- [Fedora](https://fedoraproject.org): the Linux distribution in the machine
- [PipeWire](https://pipewire.org): sound
- [Flatpak and Flathub](https://flathub.org): apps
- [objc2](https://github.com/madsmtm/objc2): Rust bindings to AppKit for the Mac app

The idea of a small Mac app that sets up and opens a whole Linux desktop in one click comes from
[Try Omarchy](https://github.com/omacom/try-omarchy), which does it for Omarchy in a QEMU VM.
Up to version 0.3 Gnomac ran on [OrbStack](https://orbstack.dev).

## License
GPL-2.0-or-later (see [LICENSE](LICENSE)). The app also holds parts under other free licences, some of them Apache-2.0, so the app as a whole is passed on under
GPL version 3. Their texts are in the menu of Linux's window: **Licences**.
