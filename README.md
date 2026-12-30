<p align="center"><img src="assets/banner.png" alt="Gnomac: a full Linux desktop on your Mac" width="860"></p>

# Gnomac

[![CI](https://github.com/sscarduzio/gnomac/actions/workflows/ci.yml/badge.svg)](https://github.com/sscarduzio/gnomac/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/sscarduzio/gnomac)](https://github.com/sscarduzio/gnomac/releases/latest)

**Linux on your Mac, without the remote desktop in between.** A full GNOME, KDE Plasma or Omarchy desktop in one Mac window, drawn by your Mac's own GPU.

- **No video stream.** The Mac window shows the very memory Linux drew into. Nothing is compressed or sent over a network.
- **One click.** Gnomac downloads Linux from its makers (Fedora 45, or Omarchy), sets it up and opens the desktop. Nothing else has to be installed.
- **Part of your Mac.** Clipboard, sound, camera, microphone, a shared folder, and Linux's servers on the Mac's `localhost`.

| GNOME | KDE Plasma | Omarchy |
|---|---|---|
| ![GNOME](docs/screenshots/gnome-desktop.png) | ![KDE Plasma](docs/screenshots/kde-desktop.png) | ![Omarchy](docs/screenshots/omarchy-desktop.png) |

| | Remote desktop | Most VM apps | **Gnomac** |
|---|---|---|---|
| Picture | Sent as video | Depends on the app | **Straight from the GPU** |
| Setup | A second computer | Often by hand | **One click** |
| Fits your Mac | Depends on the app | Often extra steps | **Built in** |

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
Open Gnomac, click **Set Up Linux…**, choose a desktop and wait: KDE Plasma took 6 to 9 minutes on an M1 Max, mostly downloads. From then on **Open** starts it.

- **Closing the lid** pauses Linux with the Mac. **Closing the window** shuts Linux down; programs with unsaved work ask first.
- **Cmd is Linux's Super key.** Copy and paste in Linux programs are Ctrl+C and Ctrl+V. ⌃⌥⌘F is full screen.
- **`~/Gnomac`** is in both, at the same path. Linux sees no other folder of the Mac. Keep code projects in Linux's own folders: they are faster there.

**[The guide](docs/guide.md)** has every page and setting, and **[ARCHITECTURE.md](ARCHITECTURE.md)** how it works.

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
- [GNOME](https://www.gnome.org), [KDE Plasma](https://kde.org/plasma-desktop/) and [Omarchy](https://omarchy.org): the desktops themselves
- [libkrun](https://github.com/libkrun/libkrun): runs Linux on the Mac; [gvproxy](https://github.com/containers/gvisor-tap-vsock): its network. Both changed for Gnomac
- [virglrenderer](https://gitlab.freedesktop.org/virgl/virglrenderer) and [Mesa](https://www.mesa3d.org): from Linux's OpenGL and Vulkan (zink, Venus) to the Mac's Metal (KosmicKrisp)
- [Fedora](https://fedoraproject.org): the Linux distribution in the machine
- [PipeWire](https://pipewire.org): sound
- [Flatpak and Flathub](https://flathub.org): apps
- [objc2](https://github.com/madsmtm/objc2): Rust bindings to AppKit for the Mac app

The idea of a small Mac app that sets up and opens a whole Linux desktop in one click comes from
[Try Omarchy](https://github.com/omacom/try-omarchy), which does it for Omarchy in a QEMU VM.

## License
GPL-2.0-or-later (see [LICENSE](LICENSE)). The app also holds parts under other free licences, some of them Apache-2.0, so the app as a whole is passed on under
GPL version 3. Their texts are in the menu of Linux's window: **Licences**.
