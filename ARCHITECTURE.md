# Architecture

```mermaid
flowchart TD
  subgraph mac["Mac"]
    app["Gnomac.app<br/>Rust: GUI (no args) or CLI (args)<br/>every guest asset compiled in"]
    cam["CamBridge.app (inside Gnomac.app)<br/>Swift: camera/mic capture → TCP<br/>its own TCC permissions"]
    win["Mac window"]
    app --- cam
  end
  subgraph vm["OrbStack machine (Fedora 44): wlgpu, or the one in settings"]
    assets["/opt/gnomac<br/>assets written by setup"]
    state["~/.local/state/gnomac/steps<br/>step + version of each finished step"]
    sess["user unit gnomac-session"]
    gs["private PipeWire +<br/>gnome-shell --devkit"]
    mdk["patched mutter-devkit<br/>Wayland client of OrbStack"]
    units["user units mac-camera / mac-mic"]
    sess --> gs --> mdk
  end
  app -- "orbctl (from the OrbStack bundle)" --> vm
  mdk --> win
  cam -- "TCP 5600 / 5601" --> units
```

## Source
| File | Role |
|---|---|
| `src/orb.rs` | Finds OrbStack (app bundle, version ≥ 2.3.0, `orbctl` inside the bundle since Finder apps have no Homebrew PATH); parses `orbctl list/snapshot list/apps list --format json`; runs scripts in the machine (`orbctl run -m M bash -s`, script on stdin) |
| `src/provision.rs` | The ordered step list, the asset table (`include_str!`), versioning and the skip/run rule |
| `src/app.rs` | Operations shared by GUI and CLI: status, setup, open/close window, export, delete; settings file |
| `src/bridge.rs` | Camera/mic: LaunchAgent plist for CamBridge + guest unit on/off |
| `src/gui.rs` | AppKit window + menu-bar item via `objc2` |
| `guest/` | Everything that runs in the machine; `steps.sh` holds every step's `check_`/`apply_` |
| `helper/CamBridge.swift` | The Mac-side capture helper |

## Provisioning model
- A step is skipped only if the machine recorded its **current version** and its **check passes**. So:
  a failed run resumes at the failed step; a new app version redoes only changed steps; drift (a mutter update
  that outdates the patched viewer, a Mesa update that outdates the Flatpak driver copy) is repaired by "Repair".
- A step's version is its number plus a hash (FNV-1a) of the assets it consumes, so editing `guest/mdk/*.patch`
  rebuilds the viewer on every machine without anyone bumping a number.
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
The cost is some `unsafe` and verbose constructors, contained in `gui.rs`. The look (sidebar of colored symbol tiles,
a hero card, cards of switch rows) is plain `NSStackView`s with layer-backed rounded fills; there are no nibs.
Preferences live in the Mac-side settings file and are pushed into the machine by `guest/prefs.sh` (gsettings on
the live GNOME session bus, `~/.config/gnomac/prefs.env` for the viewer, `systemctl --user enable/disable`).
Immersive Mode is the viewer patch `MDK_FULLSCREEN=1` → `gtk_window_fullscreen`, which OrbStack maps to macOS full screen.
Work runs on threads that write to one `Mutex`; a 0.5 s main-thread timer redraws from it, and a poller refreshes
status every 3 s (never starting a stopped machine, since `orbctl run` would).

## Finding the GNOME window
OrbStack's `apps list` gives titles but not machines. The viewer patch sets the title from `MDK_WINDOW_TITLE`
("GNOME — <machine>"), so several machines can each run a GNOME window.

## Bridges
CamBridge runs as a LaunchAgent (plist in `~/Library/Application Support/gnomac/`, not `~/Library/LaunchAgents`),
so macOS asks camera/mic permission for CamBridge itself and the bridge lives until turned off or logout.
Its designated requirement is identifier-based, so the permission survives rebuilds.

## Releases, signing and notarization
`scripts/bundle.sh` → `scripts/sign.sh app` → `scripts/dmg.sh` → `scripts/sign.sh dmg`, driven by
`.github/workflows/release.yml` on a `v*` tag. Signing (hardened runtime; the helper gets the camera and audio-input
entitlements) and notarization run only when their secrets exist; until then releases are ad-hoc signed and users
allow them once in System Settings → Privacy & Security → Open Anyway. The same workflow bumps the Homebrew cask in `<owner>/homebrew-tap` when
`TAP_GITHUB_TOKEN` is set. Details: [docs/releasing.md](docs/releasing.md).
