# Gnomac user guide

A tour of Gnomac with screenshots: the Mac app's pages, GNOME on the Mac, and what happens when you update Gnomac.
Screenshots: GNOME 51 on Fedora 45, OrbStack 2.3.0, macOS 27.

- [GNOME on the Mac](#gnome-on-the-mac)
- [Home](#home)
- [Apps](#apps)
- [Permissions](#permissions)
- [Sharing](#sharing)
- [Network](#network)
- [Machine](#machine)
- [Startup](#startup)
- [After updating Gnomac](#after-updating-gnomac)
- [Inside GNOME: shortcuts, autostart, clipboard](#inside-gnome-shortcuts-autostart-clipboard)

## GNOME on the Mac

![GNOME in its Mac window, Activities overview](screenshots/gnome-desktop.png)

GNOME runs as one Mac window titled **GNOME — *machine***. Tap **Option** for the Activities overview (OrbStack never
passes Cmd alone to Linux); ⌘+key arrives as Ctrl+key. The title bar has two Gnomac buttons:

| Button | Does |
|---|---|
| ⚙ | Brings Gnomac's window to the front on the Mac (also **Gnomac Settings** in Activities and in Quick Settings) |
| ⛶ | Toggles macOS full screen (also ⌃⌥⌘F anywhere). Needs Accessibility for Gnomac; without it Gnomac explains how to allow it |

The power menu works: Power Off stops the machine, Restart reboots it and GNOME comes back by itself, Log Out closes
GNOME and leaves the machine running.

## Home

![Home page](screenshots/settings-home.png)

Launch or show GNOME, and the settings you change most:
- **Immersive Mode**: GNOME opens in macOS full screen, title bar hidden.
- **Mac Keyboard Layout**: Linux uses the Mac variant of the Mac's layout.
- **Cmd as Super in Full Screen**: in full screen, Cmd chords (Cmd-Tab, Cmd-Space...) reach GNOME as Super.
- **Dark Style**, **Resources** (CPU, memory, disk limit; applied at the next machine start).

**Desktop** switches between GNOME and KDE Plasma. Each has its own machine; the other one stays as it is. After switching,
the main button sets up or launches the chosen desktop. See
[KDE Plasma instead of GNOME](../README.md#kde-plasma-instead-of-gnome) for what differs.

## Apps

![Apps page](screenshots/settings-apps.png)

Optional installs and imports from the Mac:
- **Google Chrome** (Google's arm64 build, updated by dnf) and **T3 Code** (official AppImage, checksum-verified).
- **Import from Mac Chrome**: logins, passwords, bookmarks and history. macOS asks you to allow Gnomac to read
  Chrome's data (Full Disk Access) the first time.
- **Import from Mac T3**, **SSH keys and config** (links `~/.ssh`), **GitHub CLI** (installs `gh` with your sign-in).
- Everything else: GNOME Software inside GNOME (Flathub and Fedora), no password needed.

## Permissions

![Permissions page](screenshots/settings-permissions.png)

**Mac Camera** and **Mac Microphone** appear in Linux while on (macOS asks once; the camera light is on only while a
Linux app uses it). Sound plays through the Mac out of the box. Nothing inside Linux asks for a password: your Mac
account is the security boundary.

## Sharing

![Sharing page](screenshots/settings-sharing.png)

Your Mac home has the same path inside Linux ("Mac Home" in Files; Downloads and Documents are the Mac's). The Linux
files are at `~/OrbStack/<machine>` in Finder.

**Share Clipboard** (KDE Plasma): text and images copied on the Mac paste in Linux, and back, while Gnomac is running. The
Mac's clipboard is read only while a Linux window is in front, and copies a password manager marks as secret stay where
they are. GNOME shares the clipboard by itself, so the switch doesn't change it.

## Network

![Network page](screenshots/settings-network.png)

Services in Linux are reachable from the Mac at `<machine>.orb.local`. Apps always see the network as online.

## Machine

![Machine page](screenshots/settings-machine.png)

Start/Stop, Close GNOME, Resources, instant snapshots (take and restore), a full backup export, **Repair** (reruns
setup: only steps that are out of date or broken run), and Delete. **Setup** shows how many setup steps are current.

## Startup

![Startup page](screenshots/settings-startup.png)

Open Gnomac at login, launch GNOME when Gnomac opens, and GNOME starting with the machine (it comes back by itself
after OrbStack or the Mac restarts).

**Check for New Versions** (on by default): once a day Gnomac asks GitHub's public API for its latest release, an
anonymous request that sends nothing about you or your Mac. When a newer Gnomac exists, the **Version** row says so
(and Home's detail line points here); **Download** opens the release page. Turn the switch off and Gnomac makes no
such request.

## After updating Gnomac

![Update the GNOME machine prompt](screenshots/setup-upgrade-prompt.png)

A new Gnomac version can change how the machine is set up (new fixes inside Linux). When Gnomac opens and the running
machine was last set up by another version (the machine records which), it asks once per launch:
- **Update Now** runs only the changed steps (usually seconds), then restarts GNOME if it was open. Save work in open
  Linux apps first.
- **Later** changes nothing; Gnomac asks again next time it opens, or use **Repair** on the Machine page.

**Update System** (menu-bar item, or `gnomac update`) also brings setup up to date after updating Linux packages.
A machine that was never set up isn't asked about: it shows **Set Up GNOME** instead. Drift on the same Gnomac
version (Fedora updated mutter, say) doesn't prompt: Home says "Repair to rebuild the viewer" instead.

## Inside GNOME: shortcuts, autostart, clipboard

GNOME runs without gnome-session here, so Gnomac does its startup work:
- **Keyboard shortcuts**: custom shortcuts from Settings → Keyboard → View and Customize Shortcuts → Custom
  Shortcuts work, as do volume and media keys. (Avoid Ctrl+Alt+F1…F12: GNOME keeps them for switching consoles.)
- **Autostart**: apps that add themselves to `~/.config/autostart` (or that you put there yourself as a `.desktop` file) start when
  GNOME starts.
- **Clipboard in terminals**: `wl-copy` and `wl-paste` are installed, so terminal apps can copy and paste.
- **Accessibility**: the screen-reader registry runs, so GTK apps start without accessibility errors.

How it works: [ARCHITECTURE.md, "Session startup"](../ARCHITECTURE.md#session-startup-what-gnome-session-would-do).
