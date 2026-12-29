# Gnomac user guide

A tour of Gnomac with screenshots: the Mac app's pages, the desktop on the Mac, and what happens when you update Gnomac.
Screenshots: GNOME 51 on Fedora 45, OrbStack 2.3.0, macOS 27.

- [GNOME on the Mac](#gnome-on-the-mac)
- [Home](#home)
- [Apps](#apps)
- [Import](#import)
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
- **Immersive Mode**: the desktop opens in macOS full screen, title bar hidden.
- **Mac Keyboard Layout**: Linux uses the Mac variant of the Mac's layout.
- **Cmd as Super in Full Screen**: in full screen, Cmd chords (Cmd-Tab, Cmd-Space...) reach the desktop
  as Super. The row says whether that works right now, or what is missing.
- **Dark Style**, **Resources** (CPU, memory, disk limit; applied at the next machine start).

**Desktop** switches between GNOME and KDE Plasma. Each has its own machine; the other one stays as it is. After switching,
the main button sets up or launches the chosen desktop. See
[KDE Plasma instead of GNOME](../README.md#kde-plasma-instead-of-gnome) for what differs.

![KDE Plasma in its Mac window](screenshots/kde-desktop.png)

## Apps

![Apps page](screenshots/settings-apps.png)

A tick means the app is in Linux. Tick what you want, untick what you don't, then click the button once: it says what it will do, such as **Install 2, Remove 1**. Nothing changes before that
click, and **Undo** goes back to what is installed. Removing asks once, and names everything that goes. The apps' settings and sign-ins stay in Linux.

Changes are made one after another, and the word under each box says how it stands. One that fails stops no other: its row says why (all of a long reason: hold the pointer on it), and it stays marked, so a
second click tries only that one. Before Linux is set up, the button reads **Set Up with 3 Apps**: it sets up Linux and installs them, as the button on Home does. A dash in the boxes means that Gnomac can't look
right now: the machine is stopped, or another setup or install is running.

In Terminal: `gnomac install chrome telegram claude`, and `gnomac remove` in the same way.
- **Google Chrome**: Google's arm64 build, updated with the system.
- **Telegram**: Telegram Desktop from Flathub. Sign in by scanning the code with your phone; it can't take over the Mac app's sign-in.
  If it says it works in Screen Reader mode, click Disable: Telegram misreads Fedora 45 there.
- **WhatsApp**: there is no WhatsApp for Linux, only other people's apps around its website. This is WhatsApp Web itself, in a
  Chrome window of its own, so it brings Chrome along. Sign in by scanning the code; removing Chrome removes it too.
- **T3 Code**: the official AppImage, checksum-verified.
- Each desktop's machine has its own apps. One you remove inside Linux (Software, Discover) shows as not installed and doesn't come
  back by itself. If an app can't be downloaded during setup, setup says so and finishes without it. It stays marked: click Install to try again.
- Everything else: Software in GNOME or Discover in KDE Plasma (Flathub and Fedora), no password needed.

### Coding agents

The page's second card installs commands for Linux's terminal, each from its maker and 250 to 500 MB large. Open a terminal, type the command and sign in there:
nothing is taken from the Mac. T3 Code finds Claude Code and Codex by itself, and OpenCode once you turn it on in T3 Code's settings; it has no support for the other two.

| | Command | In Terminal on the Mac | Desktop app |
|---|---|---|---|
| **Claude Code** | `claude` | `gnomac install claude` | None: Anthropic's is for Ubuntu and Debian only |
| **Codex** | `codex` | `gnomac install codex` | ChatGPT, which has Codex in it: `codexapp` |
| **OpenCode** | `opencode` | `gnomac install opencode` | OpenCode: `opencodeapp` |
| **Oh My Pi** | `omp` | `gnomac install omp` | None |
| **Antigravity CLI** | `agy` | `gnomac install agy` | Antigravity: `agyapp` |

- **Terminal** and **Desktop App** are two separate things, each with its own box: have the command, the desktop app, or both. Unticking one leaves the other as it is.
- Claude Code and ChatGPT come from their makers' signed Fedora repositories, so Update System updates them. The others are their makers' own downloads, over https and
  checked against the maker's signature or checksum where it publishes one (OpenCode's command has none), and look for new versions themselves.
- Removing one deletes the program only. Its settings, sign-in and history (`~/.claude`, `~/.codex`...) stay and are there again if you reinstall it.
- A command you installed yourself is yours: Gnomac says where it is, and neither replaces nor removes it.

## Import

![Import page](screenshots/settings-import.png)

What you use on this Mac, brought into Linux. Nothing on the Mac changes.
- **Chrome Profile**: sign-ins to most sites, passwords, bookmarks and history. Not Google accounts: Google signs you out everywhere
  when one sign-in is used on two systems. Sign in once in Linux; importing again leaves that sign-in alone. macOS asks you to allow Gnomac to read Chrome's data (Full Disk
  Access) the first time.
  Passwords and bookmarks saved to your Google Account are included, as far as Chrome keeps them on this Mac. Quit Chrome in Linux first.
- **T3 Code Settings**: from the T3 web app in Mac Chrome. Quit T3 Code in Linux first and have the desktop open: T3 Code opens there
  for a few seconds to take the settings.
- **SSH Keys and Hosts**: a copy of the Mac's `~/.ssh`, with what was in Linux's kept beside it. Apple's `UseKeychain` in the config is skipped. Import again to bring what changed.
- **GitHub Sign-In**: installs `gh` in Linux, signed in as on the Mac.

The row shows how it goes and, if it fails, why. An import that takes too long is stopped and says so; run it again.

## Permissions

![Permissions page](screenshots/settings-permissions.png)

**Mac Camera** and **Mac Microphone** appear in Linux while on (macOS asks once; the camera light is on only while a
Linux app uses it). Sound plays through the Mac out of the box. Nothing inside Linux asks for a password: your Mac
account is the security boundary.

The first time Chrome in Linux opens the camera, Linux asks whether **Chrome** may use it: choose Allow (GNOME) or OK (KDE Plasma). Linux
remembers a "no", and also takes it as one when you close that question, or Chrome, without answering: websites then find no camera. To be asked
again, turn **Mac Camera** off and on in Gnomac while the desktop is open, then quit Chrome in Linux and open it again. Nothing else makes
Linux forget your answer.

Each row says what its bridge is doing: waiting for the machine, ready, in use, or not allowed by macOS (then allow it in
System Settings → Privacy & Security, and turn the switch off and on).

**Local Network**: macOS counts your Linux machine as a device on your local network. The camera, microphone, passkeys, KDE Plasma's clipboard and the
Cmd keys all reach it that way, so if macOS asks whether Gnomac may find devices on your local network, choose Allow. If it doesn't let Gnomac
through, the rows and Gnomac's log say so: turn Gnomac on in System Settings → Privacy & Security → Local Network. Repair doesn't help there.
Is it on already? Turn it off and on, and keep only one copy of Gnomac on the Mac: with several, macOS can check the wrong one.

**Phone Passkeys** (off at first) let you sign in to a website in Linux Chrome with a passkey on your phone, as on the Mac: choose
**Use a phone or tablet** in Chrome's passkey window and scan the QR code with the phone. Your phone has to be near: it proves that with a
short Bluetooth message, which the Mac hears and Gnomac passes on.
- The first time, macOS asks whether Gnomac may use Bluetooth. Bluetooth has to be on, on the Mac and on the phone.
- If Chrome was open in Linux when you turned the switch on, quit it and open it again: it looks for Bluetooth only when it starts.
- The Mac listens only while Chrome waits for your phone, 10 minutes at most, and never with the desktop closed or the switch off. Only
  passkey messages reach Linux; nothing about your other Bluetooth devices does. Linux gets no other use of Bluetooth.
- It works in Google Chrome. Firefox on Linux can't use a phone for passkeys, and other browsers aren't shown the Mac's Bluetooth.

## Sharing

![Sharing page](screenshots/settings-sharing.png)

Your Mac home has the same path inside Linux ("Mac Home" in Files; Downloads and Documents are the Mac's). The Linux
files are at `~/OrbStack/<machine>` in Finder.

**Share Clipboard** (KDE Plasma): text and images copied on the Mac paste in Linux, and back, while Gnomac is running. The
Mac's clipboard is read only while a Linux window is in front, and copies a password manager marks as secret stay where
they are. The row says whether it is connected. GNOME shares the clipboard by itself, so the switch doesn't change it.

## Network

![Network page](screenshots/settings-network.png)

Services in Linux are reachable from the Mac at `<machine>.orb.local`. Apps always see the network as online.

## Machine

![Machine page](screenshots/settings-machine.png)

Start/Stop, Close the desktop, Resources, instant snapshots (take and restore), a full backup export, **Repair** (reruns
setup: only steps that are out of date or broken run), and Delete. **Setup** shows how many setup steps are current. "Unknown"
anywhere means OrbStack or the machine didn't answer; Gnomac keeps asking.

## Startup

![Startup page](screenshots/settings-startup.png)

Open Gnomac at login, launch the desktop when Gnomac opens, and the desktop starting with the machine (it comes back by itself
after OrbStack or the Mac restarts).

**Check for New Versions** (on by default): once a day Gnomac asks GitHub's public API for its latest release, an
anonymous request that sends nothing about you or your Mac. When a newer Gnomac exists, the **Version** row says so
(and Home's detail line points here); **Download** opens the release page. Turn the switch off and Gnomac makes no
such request.

## After updating Gnomac

![Update the GNOME machine prompt](screenshots/setup-upgrade-prompt.png)

A new Gnomac version can change how the machine is set up (new fixes inside Linux). When Gnomac opens and the running
machine was last set up by another version (the machine records which), it asks once per launch:
- **Update Now** runs only the changed steps (usually seconds), then restarts the desktop if it was open and a changed step needs it. Save work in open
  Linux apps first.
- **Later** changes nothing; Gnomac asks again next time it opens, or use **Repair** on the Machine page.

**Update System** (menu-bar item, or `gnomac update`) also brings setup up to date after updating Linux packages.
A machine that was never set up isn't asked about: it shows **Set Up** instead. While `gnomac setup` or `gnomac update` runs in a
terminal, Gnomac waits for it and doesn't ask. Drift on the same Gnomac
version (Fedora updated mutter, say) doesn't prompt: Home says so, and its button rebuilds the viewer.

## Inside GNOME: shortcuts, autostart, clipboard

GNOME runs without gnome-session here, so Gnomac does its startup work:
- **Keyboard shortcuts**: custom shortcuts from Settings → Keyboard → View and Customize Shortcuts → Custom
  Shortcuts work, as do volume and media keys. (Avoid Ctrl+Alt+F1…F12: GNOME keeps them for switching consoles.)
- **Autostart**: apps that add themselves to `~/.config/autostart` (or that you put there yourself as a `.desktop` file) start when
  GNOME starts.
- **Clipboard in terminals**: `wl-copy` and `wl-paste` are installed, so terminal apps can copy and paste.
- **Accessibility**: the screen-reader registry runs, so GTK apps start without accessibility errors.

How it works: [ARCHITECTURE.md, "Session startup"](../ARCHITECTURE.md#session-startup-what-gnome-session-would-do).
