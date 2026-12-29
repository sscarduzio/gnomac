# Gnomac user guide

A tour of Gnomac with screenshots: the Mac app's pages, the desktop on the Mac, and what happens when you update Gnomac.
Screenshots: GNOME 51 on Fedora 45, macOS 27, taken with Gnomac 0.3; Linux's window and some pages look different now.

- [The desktop on the Mac](#the-desktop-on-the-mac)
- [Machines](#machines)
- [Home](#home)
- [Apps](#apps)
- [Import](#import)
- [Permissions](#permissions)
- [Sharing](#sharing)
- [Network](#network)
- [System](#system)
- [General](#general)
- [After updating Gnomac](#after-updating-gnomac)

## The desktop on the Mac

![GNOME in its Mac window, Activities overview](screenshots/gnome-desktop.png)

Linux runs in one Mac window, with its whole screen in it. Cmd is Linux's Super key. In a window macOS keeps a few shortcuts for itself, such as Cmd-Tab and Cmd-Space;
in full screen Linux can have them too: see [Permissions](#permissions).
Copy and paste in Linux programs are Ctrl+C and Ctrl+V. ⌃⌥⌘F switches macOS full screen on and off.

Closing the window shuts Linux down. Programs with unsaved work ask first; Cancel there keeps Linux open.
Restart in the desktop's own menu brings Linux back in a new window; Shut Down closes it. In KDE Plasma's own menu a Cancel only holds for two minutes: then
Plasma goes on and the unsaved text is lost, unless you press **Cancel Logout** in its notice.

## Machines

![The list of machines](screenshots/machines.png)

Gnomac's window begins with a list of all Linux machines on this Mac, the one used last on top: its desktop, whether it runs, when it was last opened and how much of the Mac's disk it takes.
- **Open** starts it (**Show** brings its window to the front). **Settings**, or a click on its name, goes in: the pages below are all about that one machine. **‹ Machines** (⌘[) leads back.
- **New…** asks for a desktop and a name, and sets it up. You can go on using the others meanwhile, and choose apps for the new one while it downloads.
  It starts with the settings of the machine you used last. If setup stops halfway, the list says so, and **Set Up** goes on with it.
- **…** has **Rename** (only the name in Gnomac changes, nothing in Linux), **Shut Down** and **Delete**, which says what is lost and asks first.

With a single machine Gnomac opens straight inside it. Several can run at once. Each reads the Mac's clipboard only while its window is in front, and what you copy last, anywhere, is what
pastes. If together they could take more memory than your Mac has to spare, Gnomac asks before it opens another.

## Home

![Home page](screenshots/settings-home.png)

Open or show Linux, and the settings you change most:
- **Immersive Mode**: the desktop opens in macOS full screen.
- **Mac Keyboard Layout**: every key types what it types on the Mac, in any layout, and Linux follows when you choose another one on the Mac. The right Option key types
  the symbols; the left one is Alt in Linux.
- **Dark Style**, **Resources** (processor cores, memory, size of the disk; applied when Linux starts next). Automatic is all cores but one, and half of the
  Mac's memory, 16 GiB at most. These are limits: Linux takes memory as it needs it and gives unused memory back.

See [Several machines](../README.md#several-machines) for having GNOME and KDE Plasma side by side, and [Omarchy](../README.md#omarchy) for that experiment.

![KDE Plasma in its Mac window](screenshots/kde-desktop.png)

## Apps

![Apps page](screenshots/settings-apps.png)

A tick means the app is in Linux. Tick what you want, untick what you don't, then click the button once: it says what it will do, such as **Install 2, Remove 1**. Nothing changes before that
click, and **Undo** goes back to what is installed. Removing asks once, and names everything that goes. The apps' settings and sign-ins stay in Linux.

Changes are made one after another, and the word under each box says how it stands. One that fails stops no other: its row says why (all of a long reason: hold the pointer on it), and it stays marked, so a
second click tries only that one. Before Linux is set up, the button reads **Set Up with 3 Apps**: it sets up Linux and installs them, as the button on Home does. A dash in the boxes means that Gnomac can't look
right now: Linux is off, or another setup or install is running.

In Terminal: `gnomac install chrome telegram claude`, and `gnomac remove` in the same way.
- **Google Chrome**: Google's arm64 build, updated with the system.
- **Telegram**: Telegram Desktop from Flathub. Sign in by scanning the code with your phone; it can't take over the Mac app's sign-in.
  If it says it works in Screen Reader mode, click Disable: Telegram misreads Fedora 45 there.
- **WhatsApp**: there is no WhatsApp for Linux, only other people's apps around its website. This is WhatsApp Web itself, in a
  Chrome window of its own, so it brings Chrome along. Sign in by scanning the code; removing Chrome removes it too.
- **T3 Code**: the official AppImage, checksum-verified.
- Each machine has its own apps. One you remove inside Linux (Software, Discover) shows as not installed and doesn't come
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
  when one sign-in is used on two systems. Sign in once in Linux; importing again leaves that sign-in alone. The first time, a dialog opens on Chrome's folder: click Open
  to let Gnomac read it.
  Passwords and bookmarks saved to your Google Account are included, as far as Chrome keeps them on this Mac. Quit Chrome in Linux first.
- **T3 Code Settings**: from the T3 web app in Mac Chrome. Quit T3 Code in Linux first and have the desktop open: T3 Code opens there
  for a few seconds to take the settings.
- **SSH Keys and Hosts**: a copy of the Mac's `~/.ssh`, with what was in Linux's kept beside it. Apple's `UseKeychain` in the config is skipped. Import again to bring what changed.
- **GitHub Sign-In**: installs `gh` in Linux, signed in as on the Mac.

If Linux is off, an import starts it. The row shows how it goes and, if it fails, why. An import that takes too long is stopped and says so; run it again.

## Permissions

![Permissions page](screenshots/settings-permissions.png)

**Mac Camera** and **Mac Microphone** (both off at first) let programs in Linux use them. While on, each works only while a program in Linux
uses it (the camera light and the microphone's dot tell you), and macOS asks once whether Gnomac may. Turned off, the camera is unplugged from
Linux and the microphone gives silence, at once, also in the middle of a call.
Sound plays through the Mac out of the box. Nothing inside Linux asks for a password: your Mac account is the security boundary.

**Mac Shortcuts Go to Linux in Full Screen** (on) hands Linux what macOS otherwise keeps: Cmd-Space, Cmd-Tab, Cmd-`, Control and the arrows, Mission Control, screenshots.
macOS wants you to turn Gnomac on for that in System Settings → Privacy & Security → **Accessibility**; Gnomac offers it once, the first time you enter full screen, and until
then the Mac keeps them. These stay the Mac's: Control-Cmd-Q (lock), Control-Option-Cmd-F (full screen) and Cmd-Option-Esc (force quit).
**Control-Option-Esc** gives the others back too, until you leave the window. In a window nothing changes.

**Option as the Super Key** (off at first) needs no permission and works in a window too: the left Option key is Linux's Super key, and both Cmd keys are Alt.
The right Option key still types symbols.

**Phone Passkeys** (off at first) let you sign in to a website in Linux Chrome with a passkey on your phone, as on the Mac: choose
**Use a phone or tablet** in Chrome's passkey window and scan the QR code with the phone. Your phone has to be near: it proves that with a
short Bluetooth message, which the Mac hears and Gnomac passes on.
- The first time, macOS asks whether Gnomac may use Bluetooth. Bluetooth has to be on, on the Mac and on the phone.
- If Chrome was open in Linux when you turned the switch on, quit it and open it again: it looks for Bluetooth only when it starts.
- The Mac listens only while Chrome waits for your phone, 10 minutes at most, and never with Linux off or the switch off. Only
  passkey messages reach Linux; nothing about your other Bluetooth devices does. Linux gets no other use of Bluetooth.
- It works in Google Chrome. Firefox on Linux can't use a phone for passkeys, and other browsers aren't shown the Mac's Bluetooth.

## Sharing

![Sharing page](screenshots/settings-sharing.png)

**Shared Folder**: `~/Gnomac` on the Mac is in Linux too, at the same path ("Gnomac on the Mac" in the file manager's sidebar). Put there what both should have.
Linux sees no other files of the Mac; its own Downloads and Documents are in its disk.

**Share Clipboard**: text and pictures copied on the Mac paste in Linux, and back, up to 10 MB. The Mac's clipboard is read only while Linux's window
is in front, and copies a password manager marks as secret stay where they are. The switch applies when Linux starts next.

## Network

![Network page](screenshots/settings-network.png)

Linux uses the Mac's connection, with its VPN and name servers. A server on port 3000 in Linux is `http://localhost:3000` on the Mac, by itself; other devices can't reach it.
If the Mac or another machine already uses that port, it stays theirs and Linux shows a message. The Mac's own servers are at `host.docker.internal` in Linux.

## System

![System page](screenshots/settings-system.png)

The name, Shut Down, Resources, snapshots (take and restore; Linux shuts down for them), **Repair** (reruns
setup: only steps that are out of date or broken run), and Delete. **Setup** shows how many setup steps are current. "Unknown"
anywhere means Linux didn't answer; Gnomac keeps asking.

Each machine is a folder on the Mac, `~/Library/Application Support/Gnomac/machines/<machine>/`, with Linux's disk and its settings in it. The disk can grow to 100 GB and takes only what is in it.
If the Mac loses power or crashes, the last moments of work in Linux can be missing; the order of what was written is kept, so the disk itself should stay intact.
If only Linux or Gnomac crashes, nothing is lost that Linux had confirmed as saved.
Machines that Gnomac 0.3 and older made are in OrbStack; this version leaves them alone.

## General

![General page](screenshots/settings-general.png)

What belongs to the Mac, not to one machine: open Gnomac at login, and open the machine you used last when Gnomac opens.
**macOS Permissions** opens System Settings: macOS asks once for the camera, the microphone and Bluetooth, for all machines.

**Check for New Versions** (on by default): once a day Gnomac asks GitHub's public API for its latest release, an
anonymous request that sends nothing about you or your Mac. When a newer Gnomac exists, the **Version** row says so
(and Home's detail line points here); **Download** opens the release page. Turn the switch off and Gnomac makes no
such request.

## After updating Gnomac

![Update the GNOME machine prompt](screenshots/setup-upgrade-prompt.png)

A new Gnomac version can change how the machine is set up (new fixes inside Linux). When Gnomac opens and the running
machine was last set up by another version (the machine records which), it asks once per launch:
- **Update Now** runs only the changed steps (usually seconds), and says so if Linux has to restart for them.
- **Later** changes nothing; Gnomac asks again next time it opens, or use **Repair** on the System page.

**Update System** (menu-bar item, or `gnomac update`) also brings setup up to date after updating Linux packages.
A machine that was never set up isn't asked about: it shows **Set Up** instead. While `gnomac setup` or `gnomac update` runs in a
terminal, Gnomac waits for it and doesn't ask.

How it works: [ARCHITECTURE.md](../ARCHITECTURE.md).
