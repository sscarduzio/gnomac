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
- [Several machines](#several-machines)
- [Full screen](#full-screen)
- [Updates](#updates)
- [Names and folders](#names-and-folders)
- [Omarchy](#omarchy)
- [What the Chrome import does](#what-the-chrome-import-does)
- [What setup does inside the machine](#what-setup-does-inside-the-machine)
- [All pages at a glance](#all-pages-at-a-glance)

## The desktop on the Mac

![GNOME in its Mac window, Activities overview](screenshots/gnome-desktop.png)

Linux runs in one Mac window, with its whole screen in it. Cmd is Linux's Super key. In a window macOS keeps a few shortcuts for itself, such as Cmd-Tab and Cmd-Space;
in full screen Linux can have them too: see [Permissions](#permissions).
Copy and paste in Linux programs are Ctrl+C and Ctrl+V. ⌃⌥⌘F switches macOS full screen on and off.

**When you close the lid, do nothing else:** Linux pauses with the Mac and goes on when you open it. Connections to other computers may have to be made again.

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

See [Several machines](#several-machines) for having GNOME and KDE Plasma side by side, and [Omarchy](#omarchy) for what is different there.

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

Turning it on has a price. Gnomac's engine is closed off from the rest of your Mac, so that Linux can't reach your files even through a bug in it; with Accessibility, such a bug could type
and click in your Mac's other programs. If you'd rather not, use Option as the Super key: it needs no permission.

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

## Several machines
**New…** in the list sets up one more Linux, with any desktop; two of the same kind are fine. Each has its own disk, apps and settings, and nothing one does touches another.
A new one starts with the settings of the machine you used last. In a terminal: `gnomac machines` lists them, `gnomac --machine NAME COMMAND` is about one of them,
and `gnomac --machine "Work" setup --desktop gnome` sets up a new one. Without `--machine`, commands are about the machine used last.

Several can run at once, each in its own window. The Mac's clipboard goes to the one in front; the camera and the microphone can be used in all of them.
If they could take more memory than the Mac has to spare, Gnomac asks before it opens another.

## Full screen
**Control-Option-Command-F** (or **Full Screen** in the menu-bar item, or `gnomac fullscreen`) switches the window
in and out of macOS full screen, in its own Space. Linux's screen takes the size of the window. Gnomac needs no permission for it.

macOS still shows a few things over a full-screen app. These are your Mac's settings; Gnomac doesn't change them:

- **Menu bar** slides down when the pointer pushes against the top edge. Keep System Settings → Control Center →
  *Automatically hide and show the menu bar* on **In Full Screen Only** (the default): **Never** keeps it on screen.
- **Dock** appears when the pointer reaches its edge. Desktop & Dock → Position on screen puts it on another side.
- **Hot corners** (Desktop & Dock → Hot Corners…) fire in full screen too.

## Updates
**Update System** in the menu-bar item (or `gnomac update`) shuts Linux down, takes a `pre-update-…` snapshot
(the last two are kept), starts Linux again, runs `dnf upgrade` and `flatpak update` there, then rechecks setup. The older snapshots go only
after all of that worked. If it fails, the error names the snapshot to restore. It stays on the same Fedora release.

## Names and folders
A machine's name can be changed at any time. Its folder keeps its name (`gnomac-kde`, `gnome`, then `gnomac-kde-2`...), and nothing in Linux changes. Its settings are in the
folder, in `machine.json`.

Links open Gnomac's pages from the Mac: `gnomac://machines`, `gnomac://settings` and `gnomac://settings/system` (any page), `gnomac://fullscreen`, `gnomac://update` (asks first). They are about the machine used last;
*Gnomac Settings* inside Linux (in the launcher; in Omarchy also in its menu, under Setup) and the gear in the title bar of its window open the settings of that Linux.

## Omarchy

![Omarchy in its Mac window](screenshots/omarchy-desktop.png)

**New…** also lists [Omarchy](https://omarchy.org). Gnomac installs it unchanged from Omarchy's own servers (its stable channel, some 3 GB), with the steps
of Omarchy's own installer, in a machine of its own. Two things differ from that installer: the disk isn't encrypted (the Mac's is, with FileVault), and there is no lock
screen (the Mac has one). Cmd is Omarchy's Super key; as Cmd-Space is Spotlight's in a window, Omarchy's menu also opens with Option-Space. Apps come from Omarchy's own menu, and *Update System* runs its own update.

## What the Chrome import does

**Import → Chrome Profile** (or `gnomac chrome-import [PROFILE]`) copies a Mac Chrome profile's cookies
(sign-ins to most sites), saved passwords, bookmarks and history into Chrome in Linux, so you don't sign in again there.
**Google accounts are not copied**: Google signs you out everywhere, on the Mac too, when one sign-in is used on two systems. Sign in to
Google once in Linux; an import leaves that sign-in alone. Signing in to Chrome there also brings synced passwords and bookmarks.
Quit Chrome in Linux first; Mac Chrome can stay open. The first time, macOS's own dialog opens on Chrome's folder: click Open, and
Gnomac may read it. Then macOS asks whether Gnomac may use Chrome's key from your Keychain. Gnomac decrypts each secret with it and re-encrypts it with Linux Chrome's built-in key in memory, and
sends it to Linux over ssh; nothing decrypted is written on the Mac. Inside Linux those secrets
are then protected only by Linux's file permissions. Replaced files are kept as `*.before-import`. Sites
that tie a sign-in to the device (banks, for example) still ask you to sign in. Passwords
and bookmarks saved to a Google Account come along too, into the Linux profile's own; one that is in both places is taken from the profile. Secrets
Gnomac can't decrypt (Chrome 158+ "v11", in profiles kept outside Chrome's usual folder) are left out, and the result says how many.

Every import ends within a few minutes, with the result or the reason it failed under its row on the Import page.

## What setup does inside the machine
Everything is in [`guest/steps.sh`](../guest/steps.sh), one `check_`/`apply_` pair per step:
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

## All pages at a glance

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

How it works: [ARCHITECTURE.md](../ARCHITECTURE.md).
