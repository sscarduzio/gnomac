# Gnomac

A Mac app that gives you a full GNOME desktop in one window, with [OrbStack](https://orbstack.dev) as the only backend.
Download the app; if OrbStack is missing it tells you to install it, then it creates a Fedora 44 machine, sets it up,
and opens GNOME. It also manages the machine, its files, snapshots and backups, and optional camera/mic bridges.

Like "try a Linux desktop" apps that boot a QEMU VM, but GNOME runs on the Mac's GPU, starts in seconds, shares
your Mac home, and sound works without setup.

## Requirements
- Apple Silicon Mac, macOS 14 or newer
- OrbStack 2.3.0 or newer (first version with GPU and Linux GUI apps). The app never installs it for you.
- About 6 GB of disk for the machine

## Use
Open `Gnomac.app`. Click **Set up GNOME** (about 6–10 minutes the first time, mostly package downloads), then
**Open GNOME**. A menu-bar item opens and closes GNOME and toggles the bridges.

In GNOME: tap **Option** for the overview (OrbStack never passes Cmd alone to Linux); ⌘+key arrives as Ctrl+key.
Your Mac home is at the same path inside Linux ("Mac Home" in Files); the Linux files are at `~/OrbStack/<machine>` on the Mac.

| Button | What it does |
|---|---|
| Set up / Repair | Creates the machine if needed, then runs every setup step that is missing, outdated or broken. Safe to rerun. |
| Open / Close GNOME | Starts or stops the GNOME session (a systemd user unit in the machine) and brings its window forward |
| Start / Stop / Delete | The OrbStack machine itself. Delete asks first. |
| Take Snapshot / Restore | OrbStack's copy-on-write snapshots (instant). Restore asks first. |
| Export Backup | Full copy of the machine to `~/gnomac backups/<machine>-<time>.tar.zst` (`orbctl import` restores it) |
| Mac camera / microphone | Bridges into Linux, on until you turn them off. macOS asks once for permission for "CamBridge". |
| Extras | Google Chrome (Google's arm64 repo) and T3 Code (official AppImage, checksum-pinned), installed by the next Set up |

The machine is called `gnome`; set `machine=<name>` in `~/Library/Application Support/gnomac/settings`, or
`GNOMAC_MACHINE=<name>`, to use another one.

## What setup does inside the machine
Everything is in [`guest/steps.sh`](guest/steps.sh), one `check_`/`apply_` pair per step:
- GNOME Shell 50 in `--devkit` mode, shown on the Mac by OrbStack as one window; a systemd user unit with linger
  starts it at boot. It stops Fedora's own PipeWire while GNOME runs and uses its own.
- A Vulkan layer that hides 8-bit index buffers on OrbStack's GPU, which draws nothing with them
  ([orbstack/orbstack#2851](https://github.com/orbstack/orbstack/issues/2851)); without it GNOME Shell shows no text.
- A patched `mutter-devkit` viewer (built in the machine from Fedora's source RPM): 60 Hz instead of 0 Hz, which
  fixes seconds of input lag in GTK 4.24 apps, and a window title per machine. Bind-mounted in a private mount
  namespace; the package itself is untouched.
- **The Mac is the security boundary.** The machine belongs to one Mac user, who already has passwordless sudo in
  it, so nothing inside asks for a Linux password: polkit allows every action for that user (GNOME Software
  installs RPMs, Settings changes system settings), the login keyring has no password (Chrome and other apps never
  prompt), and there is no GNOME lock screen or user switching (lock the Mac instead).
- NetworkManager off, so apps see the network as online.
- rtkit without its self-imposed process limit: OrbStack machines share one kernel, so with two Fedora machines
  running, the second rtkit could not start and GNOME took two minutes to appear.
- Flatpak with Flathub, plus the machine's Venus Vulkan driver for Flatpak apps (Flathub's arm64 runtime has none).
- Overlay key on Option.
- PipeWire quantum 2048 (OrbStack's sound card crackles below that) and new outputs at 100% volume.
- A "Mac Home" bookmark in Files.

## Build
```bash
cargo test
```
```bash
./scripts/bundle.sh
```
That builds `dist/Gnomac.app` (ad-hoc signed). The CLI is the same binary: `Gnomac.app/Contents/MacOS/Gnomac help`
lists `status`, `setup`, `open`, `close`, snapshots, export, bridges.

Signing and notarization are not done yet; `scripts/bundle.sh` says where the Developer ID and `notarytool` go.

## Known limits (OrbStack)
- Cmd alone never reaches Linux; Cmd+key arrives as Ctrl+key.
- A covered GNOME window is throttled to 1 frame/s by OrbStack.
- No camera passthrough and a silent microphone in OrbStack itself, hence the bridges.

More: [ARCHITECTURE.md](ARCHITECTURE.md), [docs/e2e.md](docs/e2e.md).

## License
GPL-2.0-or-later (see [LICENSE](LICENSE)), matching mutter, whose patched viewer source is part of this repo.
