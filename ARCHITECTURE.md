# Architecture

![Gnomac architecture](docs/architecture.svg)

- **Gnomac.app** holds the app itself (Rust) and the engine: the programs that run Linux in a virtual machine and show its screen in a Mac window.
  Every file for Linux's side is compiled into the app's binary.
- Setup writes the desktop's assets to `/opt/gnomac` and records each finished step and its version in
  `~/.local/state/gnomac/steps`.

## Source
| File | Role |
|---|---|
| `src/vm.rs` | The machines: folders with Linux's disk, its ssh key and `machine.json`; start and stop, snapshots, resources; runs scripts in Linux over ssh (script on stdin) |
| `src/first.rs` | A new machine: downloads and checks Fedora's image, makes the disk, the ssh key and the first start's settings |
| `src/provision.rs` | What differs between GNOME and KDE (`Desktop`), the ordered step list, the asset table (`include_str!`), versioning, the skip/run rule, what a machine recorded |
| `src/app.rs` | Operations shared by GUI and CLI: status, setup, open and close, update, delete; the settings (`Store`) |
| `src/bridge.rs` | Phone passkeys: between Chrome in Linux and the Mac's Bluetooth (`src/bluetooth.swift`) |
| `src/chrome.rs`, `src/dotfiles.rs`, `src/t3.rs` | The imports |
| `src/gui/` | AppKit window + menu-bar item via `objc2`: `mod.rs` (shared state, worker, poller, controller), `actions.rs` (what controls do, redraw), `text.rs` (every status text, pure and tested), `pages.rs` (widgets, one function per page), `hotkey.rs` (Control-Option-Command-F) |
| `guest/` | Everything that runs in the machine; `steps.sh` holds every step's `check_`/`apply_` |

## Provisioning model
- A step is skipped only if the machine recorded its **current version** and its **check passes**. So:
  a failed run resumes at the failed step; a new app version redoes only changed steps; drift (a Mesa update that outdates the Flatpak driver copy) is repaired by "Repair".
- A step's version is its number plus a hash (FNV-1a) of the assets it consumes and of its code in `steps.sh`: `check_`,
  `apply_`, and every variable and helper they use, directly or not (`step_code`; comments don't count). Editing
  a file under `guest/`, a package list or a helper reruns exactly the steps that use it, on the desktops that use it:
  a KDE-only change means nothing to a GNOME machine.
- **A machine has one desktop.** The first thing setup writes is the desktop's name, `~/.config/gnomac/desktop`; setup and opening refuse a machine made for another
  one, whatever name, setting or override points at it.
- **A machine is its folder.** The folder's name never changes; the name people see is in `machine.json`. A new one is noted down as `.new-<name>.json` (desktop, name, settings), so it
  is in the list and has settings while it is still downloading; `first.rs` merges that into the folder's `machine.json`. `unfinished` stays there until setup came to its end once.
- One setup or update of a machine at a time: a lock file next to the settings, shared by the app and the CLI.
- The picture timing (`kde/hold.cpp`, `gnome/hold.c`) is compiled in Linux, so it fits the KWin or GNOME that is there. If it doesn't fit, or the desktop
  crashed with it (GNOME: within a minute), it starts without: the desktop comes up either way.
- `apply_` runs as the default user; root parts use `sudo -n` (the machine's user has passwordless sudo).
- Scripts are wrapped in `{ … } </dev/null` so bash parses all of the script before running it, and no command can
  read the rest of the script from stdin.

## Trust model
The Mac account is the security boundary; the machine has one user with passwordless sudo.
Setup removes every Linux-side prompt that would only stop that same user: polkit allows all actions for wheel,
the login keyring is unencrypted, GNOME's lock screen and user switching are locked down. Linux is a virtual machine of its own, with its own kernel and SELinux on. Of the Mac's files it sees one folder,
`~/Gnomac`. ssh to it, and Linux's servers on the Mac's `localhost`, are open to the Mac's own programs only, not to the network.

## GUI
`objc2` + AppKit, no UI toolkit: native controls, dark mode and accessibility for free, no web view.
`egui`/`iced`/`slint` would draw non-native widgets and pull a renderer for what is two dozen buttons and labels.
The cost is some `unsafe` and verbose constructors, contained in `src/gui/`. The look (sidebar of colored symbol tiles,
a hero card, cards of switch rows) is plain `NSStackView`s with layer-backed rounded fills; there are no nibs.
Preferences live in each machine's `machine.json`, those of the app itself and the machine used last in `app.json` (`~/Library/Application Support/gnomac/`), and are pushed into the machine by `guest/prefs.sh` (gsettings on
the live GNOME session bus).
Immersive Mode starts the engine's window in macOS full screen; `gnomac fullscreen` and Control-Option-Command-F switch it live.
Work runs on threads that write to one `Mutex`; a 0.5 s main-thread timer redraws from it, and a poller refreshes
status every 3 s while the window is on screen or something is changing, every 30 s otherwise. **Looking never starts a
stopped machine**: everything but setup and opening looks inside through `Vm::peek`, which gives up when Linux is off, and has a deadline. A question Linux didn't answer is shown as unknown, never as "no". The window keeps
status, progress and messages for each machine (`Side`). A panicking action ends as an error instead of leaving
the app busy. Settings are read from disk for every change (`gnomac set` in a terminal changes
them too), read again right before a write, and written atomically; a `GNOMAC_MACHINE` or `GNOMAC_DESKTOP` override is
never saved.

**Preferences** (dark, text size, keyboard layout) are applied one by one, and only when Gnomac's value differs from what it
last applied in that machine (`~/.local/state/gnomac/prefs`, `guest/pref.sh`), on every open, also when the desktop
already started with the machine. So what you change inside Linux stays until you change that preference in Gnomac.
The keyboard layout is an xkb symbols file, made from what macOS says each key types with Shift, Option and both, dead keys too (`src/keyboard.rs`), so it works for every
layout. `/etc/xkb/symbols/mac_a` and `mac_b` take turns, because a desktop reads a layout again only when its name changes; a file that xkb refuses is deleted and nothing
changes. A desktop that started before `/etc/xkb` was there would not find them: it keeps its layout, and gets the Mac's at the first open after a restart. A layout without Latin letters gets U.S. as a second one, for shortcuts. `gnomac watch`, which runs as long as Linux, hears from macOS that another layout was chosen. Immersive Mode is read when Linux starts.

## The engine
Branch `open-base` of this repository, with its own history. `scripts/bundle.sh` puts a finished build of it into the app ([docs/releasing.md](docs/releasing.md)).

| Part | Role |
|---|---|
| `start.sh` | Runs one machine's folder: network, window, ports, the shared folder, then the desktop. Ends when Linux is off |
| `win` | The Mac window. It holds libkrun, which runs Linux on Apple's Hypervisor, and gives it a screen, keyboard, mouse, sound, a disk, the shared folder and the camera |
| `virgl_render_server` | Linux's drawing: Vulkan commands from Mesa's Venus driver, run on the Mac's GPU by KosmicKrisp (Vulkan on Metal) |
| `gvproxy` | The network: Linux's connections go out as the Mac's own |
| `ports.sh` | What listens in Linux is at the same port of the Mac's `localhost` |

- **Picture:** OpenGL → zink → Venus → KosmicKrisp → Metal. The memory Linux drew into is what the window shows; nothing is compressed or copied.
- **Size:** Linux's screen gets the window's size once that has settled.
- **Keys:** as they are pressed; Cmd is Linux's Super key. macOS keeps what it takes first (Cmd-Tab, Cmd-Space), except in full screen: there the window turns those off with Apple's
  `PushSymbolicHotKeyMode`, which needs the Accessibility permission and ends by itself when the window leaves the front or its process dies (`capture.m`). With "Option as the Super
  Key" the window swaps left Option and Cmd before Linux sees them.
- **Closing:** the window runs `gnomac-quit` in Linux. Every program is asked to close; once none is left, Linux shuts down. A second close within 30 s brings the
  Mac's own question, whether to shut down anyway.
- **Restart:** the engine ends with exit code 10 when Linux asks for a restart. `gnomac watch`, a process that the app and `gnomac open` leave behind while Linux
  runs, then starts it again, in a new window with the settings of that moment. It ends with Linux.
- **Machine folder** (`~/Library/Application Support/Gnomac/machines/<name>/`): `disk.img`, `seed.iso` (user and ssh key for the first start), `key`, `known_hosts`, `machine.json`,
  `lock` (held while Linux runs), `snapshots/`, and logs (`win.log`, `start.log`, `ports.log`). `ctl` takes commands for the window, one a line: `full`, `say TEXT`, and for the tests `shot`, `size W H`,
  `click X Y`, `key CODE`.
- **Disk flushes** are barriers: the Mac keeps the order of writes but doesn't wait until they are on the drive. After a power cut or a crash of the Mac the newest writes can be
  missing, and the disk should stay intact (not tested with a real power cut). A crash of Linux or of Gnomac alone loses nothing that Linux had confirmed as saved. `SYNC=2`, read by the engine, is the strictest mode; the app has no switch for it.
- Snapshots are APFS copies of the disk, made with Linux off: they take no space until one of the two changes.

## Desktops
`provision::Desktop` is the table of desktops. Steps in `STEPS` belong to one desktop or (most of them) to all; the
machine records its own in `~/.config/gnomac/desktop`; whatever else differs in the app is a method of `Desktop`. `GNOMAC_DESKTOP` and `GNOMAC_MACHINE` choose for one command.

| | GNOME | KDE Plasma |
|---|---|---|
| Steps of its own | desktop, gnome, gnomewall, session | kdedesktop, kdekeys, kde, kdewall, kdesession |
| Session | `gnome/desk.service`: `gnome-session` on the machine's screen | `kde/desk.service`: `startplasma-wayland` on the machine's screen |
| Preferences | `prefs.sh` (gsettings) | `kde/prefs.sh` (kwriteconfig6 `--notify`, plasma-apply-colorscheme) |
| Default wallpaper (`guest/wallpaper/`) | dconf system default, not locked: a wallpaper the user set wins | a wallpaper package; `kde-default.js` runs once in Plasma (`contents/updates`) and sets it where no picture was ever saved |
| No lock, no sleep | locked dconf defaults | `kwin_wayland --no-lockscreen`, immutable `/etc/xdg/{kscreenlockerrc,powerdevilrc}` |
| Power menu | GNOME's own (gnome-session, logind) | Plasma's own; Log Out brings a new desktop in 2 to 3 s |
| Clipboard | `clip-sink.py` too, through our Shell extension (`gnome/clip.py` stands in for wl-copy and wl-paste): mutter lets no program watch the clipboard | `clip-sink.py`, with `wl-copy` and `wl-paste` |
| Passwords | gnome-keyring, passwordless login keyring | the same; KWallet is off |

**Omarchy** (`guest/omarchy/`) is an experiment. There is no image of it that starts without questions, so Fedora's image starts once as a helper, with a second empty disk,
and `make.sh` installs Omarchy on that with pacman, in the order of Omarchy's own installer; the helper is then deleted (`src/first.rs`). Omarchy itself is unchanged. Gnomac adds a unit
that starts its session (`desk.service`), and one file Omarchy reads for such additions (`gnomac.lua`): the size and scale of the Mac's window.

KDE only:
- **Picture timing** (`kde/hold.cpp`, loaded into KWin; `gnome/hold.c` for GNOME, where Firefox showed 40 pictures of a video a second without it): the virtual screen says "shown" before macOS has let go of the picture before. Drawn into again at once it could tear,
  so that one goes back a little later.
- **Stop time** (`kde/stop.conf`): plasmashell sometimes locks itself up while it closes, long after its layout is saved; it gets 2 s, not 40.
- **Closing** (`kde/quit.js`, run in KWin): asks every window to close. Plasma's own log-out goes on two minutes after a "Cancel", and the unsaved text is gone.

Video: Firefox and Google Chrome decode VP9 and H.264 on the Mac's video chip through a VA-API driver of ours (`gnomac_drv_video.c`). For H.264 Firefox needs `libavcodec-freeworld`:
setup installs it from RPM Fusion's free repository, which it adds to the machine. If that can't be reached, setup says so and goes on, and Firefox decodes H.264 in software.

## What connects Linux and the Mac
Camera, microphone, sound and clipboard are the engine's, passkeys the app's.

- **Camera:** a USB webcam for Linux (`guest/camera.py`), filming on the Mac only while a program in Linux uses it.
- **Microphone and sound:** the virtual machine's sound card. The Mac records only while a program in Linux does.
- **Clipboard** (`guest/clip-sink.py`): copies are told apart by the pasteboard's change count and by Linux's own notice, not by their
  contents (but for the second after one crossed, when Linux may report it twice), so the same text copied again after a password is sent again and the password doesn't stay on the other side. The Mac's clipboard is read only
  while Linux's window is in front. Copies marked secret, and those over 10 MB, are not sent. `scripts/test_clip_sink.py` checks Linux's side in CI. Its port is reached through ssh, so nothing
  listens on the Mac, and each connection first proves itself with a token (`guest/sinkauth.py`, `scripts/test_sinkauth.py`).
- **Passkeys** (`src/bridge.rs`, `guest/passkey-sink.py`): stands in for Linux's Bluetooth. The two halves talk over an ssh command's stdin and stdout, so no port is open on either side.

## Releases, signing and notarization
`scripts/bundle.sh` → `scripts/sign.sh app` → `scripts/dmg.sh` → `scripts/sign.sh dmg`, driven by
`.github/workflows/release.yml` on a `v*` tag. Signing (hardened runtime; the app gets the camera and audio-input
entitlements) and notarization run only when their secrets exist; until then releases are signed with Gnomac's own certificate and users
allow them once in System Settings → Privacy & Security → Open Anyway. The same workflow bumps the Homebrew cask in `<owner>/homebrew-tap` when
`TAP_GITHUB_TOKEN` is set. Details: [docs/releasing.md](docs/releasing.md).

## Settings of older versions
Gnomac 0.3 kept one set for all machines in `~/Library/Application Support/gnomac/settings`. That file is only read, so going back to 0.3 finds it as it was: a machine without settings of its own
gets them from there when the app starts (`take_over`), and so does the first new one.

## Several machines at once
Each has its own process, window, ports and sockets. A window reads the Mac's clipboard only while it is in front; a copy in any Linux goes to the Mac. Each opens the camera and the
microphone for itself, and macOS shares them. The Mac's Bluetooth is one: it listens while Chrome in any of them waits for a phone, and only those hear it (`bridge.rs`).

## New machines

`src/first.rs` downloads Fedora's official image for virtual machines from Fedora (three addresses, tried in turn), checks it against the checksum in the source, and writes
it to the machine's disk (100 GB, of which only what is used takes space on the Mac). `seed.iso` tells the first start the user (passwordless sudo) and the ssh key.
`FEDORA` is the release for new machines; `TESTED` gates setup on existing ones. Machines that Gnomac 0.3 and older made in OrbStack are not touched.

## GNOME's session

`gnome/desk.service` starts GNOME unchanged: `gnome-session` on tty1, with its settings daemons, autostart and power menu. It is not enabled: the engine
starts it once the Mac's folder is there. The `gnomac@gnomac` extension (installed for the system, turned on in dconf) offers `dev.gnomac.Shell` on the
user's bus: `Types`, `Read`, `Write` and the signal `Changed` for the clipboard, and `Quit`, which `gnomac-quit` calls when the Mac window is
closed: GNOME asks about unsaved work, then the machine shuts down.
