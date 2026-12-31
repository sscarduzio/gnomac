# Changelog

What changed in each version of Gnomac. The section of a version becomes the text of its GitHub release (`scripts/release-notes.sh`).

## 0.4.0 - 2026-12-31

- **Gnomac runs Linux itself.** OrbStack is no longer needed: the app brings its own open-source engine, and nothing else has to be installed. It needs macOS 27 on an Apple silicon Mac.
- **Linux is closed off from the rest of your Mac.** The engine runs in a macOS sandbox: Linux sees only the folder `Gnomac` in your home, and a program that broke out of Linux would still not get at your files.
- **Pages with smooth-edged 3D no longer crash Chrome's graphics.**
- **Each Linux window has its own name and sign** when you switch with Cmd-Tab, so that you can tell it from Gnomac's own.
- **All your Linux machines in one list.** Gnomac's window begins with it: open, rename, shut down or delete each, and set up new ones, also several with the same desktop.
  Going into one shows the pages you know, about that machine only; "‹ Machines" (⌘[) leads back. The Desktop choice on Home is gone.
- **Each machine has its own settings.** What you had set applies to the machines you have, and to the first new one. Opening at login, opening Linux with Gnomac and the check for
  new versions are for all, under General.
- **Gnomac's window stays where it is when Linux opens,** and Gnomac stays in the Dock while it is open. A gear in the title bar of Linux's window brings it back,
  as does "Gnomac Settings" in Linux; in Omarchy that is also in its menu, under Setup.
- **Closing the lid only pauses Linux,** closing its window shuts it down: Home says so while Linux is open.
- **Closing Linux while it installs something** waits until the installation is finished, and says so. Before, nothing happened.
- **VoiceOver and Voice Control** can press everything in the window, also the pages at the side and the machines in the list, and switches say their names. Hide (⌘H), Minimize (⌘M), and copying and pasting in its text fields work.
- **Option can be Linux's Super key** instead of Cmd, which is then Alt (Permissions, or `gnomac set option-super on`). Works in a window too and needs no permission.
- **Omarchy: Option-Space opens the menu and nothing else.** It also started dictation, which keeps the right Option key and Ctrl-Option-Space.
- **Importing from Mac Chrome and T3 needs one click, not Full Disk Access:** a dialog opens on Chrome's folder, and Open lets Gnomac read it. Nothing to drag, nothing to restart. If Linux is off, an import starts it.
- **Two at once:** machines can run side by side. If your Mac may be short of memory for it, Gnomac asks first.
- **In Terminal:** `gnomac machines`, `gnomac --machine NAME ...` and `gnomac rename NAME`. `gnomac setup` on a Mac without a machine now sets up KDE Plasma, as the window
  suggests, not GNOME: `--desktop gnome` for that. Commands are about the machine used last. The `machine=` lines in the old settings file are no longer read once a machine was used.
- **H.264 video in Firefox is decoded by the Mac's video chip**, as VP9 is. Setup adds RPM Fusion's free repository to the machine for it (10 MB to download).
- **KDE: full-screen video stays smooth.** After some seconds a video at 60 pictures a second could fall to 40: Plasma sent each picture just before the Mac took
  the next one, and every third came too late. Now none do, and each is on the screen a sixtieth of a second sooner.
- **KDE: no more stumble as a video starts.** Soon after it went full screen it fell to 40 pictures a second for two or three seconds.
- **KDE: pages heavy on graphics, about twice as fast in full screen.** An app that can't keep up with the display is now painted for instead of
  handing its pictures to the Mac: a very heavy page went from 30 to 60 pictures a second. Films are still handed over, which saves power.
- **Trackpad:** pages in Chrome and Firefox stay with your fingers; Chrome followed a tenth of a second late. Websites that you installed as apps from
  Chrome's own menu start Chrome without this, unless it is open already.
- **Omarchy:** a third desktop to choose next to GNOME and KDE Plasma, straight from Omarchy's own servers, in a machine of its own.
- **Fedora 45 only.** Fedora 44 is no longer supported.
- **Machines from Gnomac 0.3 and older stay in OrbStack, untouched:** this version sets up a new one, on an engine of its own.

## 0.3.2 - 2026-12-27

- **GNOME: no more wrong patches in a fast-moving picture** after its window changed size. For a moment, a few squares could show the picture before or after.

## 0.3.1 - 2026-12-27

- **KDE no longer gets slower the longer OrbStack runs.** After some hours, animations and video could fall from 60 pictures a second to 15 or fewer: OrbStack told
  Plasma the time of each picture by a clock that drifts away from Linux's. Update the machine when Gnomac asks, then close and open the desktop once.
- **GNOME uses less power when the picture moves.** Its viewer hands each picture straight to the Mac instead of drawing it once more: about 2 W less for a 4K
  video at 60 pictures a second in full screen, on an M1 Max.
- **GNOME comes back by itself after a crash**, within seconds. It was meant to, but stayed closed.
- **Setup no longer fails now and then on a busy Mac** while it builds GNOME's window viewer.

## 0.3.0 - 2026-12-25

- **A clearer Apps page:** a tick means the app is in Linux. Tick and untick as you like, then click once: the button says what it does ("Install 2, Remove 1"), and Undo takes your changes back.
  One that fails doesn't stop the others, says why, and stays marked for a second try.
- **Coding agents:** the Apps page has a second card: Claude Code, Codex, OpenCode, Oh My Pi and Antigravity CLI, to tick like the apps. They come from their makers, and work at once in
  every terminal; T3 Code finds Claude Code and Codex. Removing one keeps its settings, sign-in and history; a copy you installed yourself is left alone.
- **Their desktop apps** have a column of their own, so you can have the command, the app or both: ChatGPT with Codex, OpenCode and Antigravity.
- In Terminal: `gnomac install claude codex omp` (`remove` takes several too), or at setup `--extras claude,codex`.
- **Your voice reaches Linux almost at once:** some 15 ms on the way instead of about 150, and still without holes.
- **A sharper camera picture:** it is no longer compressed on its way to Linux.
- **GNOME: smoother 30 fps video in Chrome.** It dropped about 7% of the pictures; now usually 2 to 3%. GNOME also follows the rate of the Mac's screen, 120 Hz too, instead of always 60.
- **GNOME: the mouse pointer follows your hand more closely.** The Mac draws it now, about one picture sooner than before.
- **KDE: 4K video takes less power.** At 60 fps the whole Mac uses about 10% less: Plasma no longer draws every picture a second time.
- **KDE: right colours in video players that leave the drawing to Plasma.** They could come out all red (mpv with `--vo=dmabuf-wayland`, for one).
- **Every language shows as text**, not as empty boxes: Korean, Chinese, Bengali, Khmer and many more had no font. Linux now draws what macOS draws, all but a few of the
  rarest Chinese characters. Updating adds the fonts to the machines you have (some 160 MB); restart an app that was open to see them.
- **Mac Microphone off means off:** Linux apps took OrbStack's own microphone then, and macOS could ask whether OrbStack may use the microphone. Linux no longer sees that one.
- **The camera and microphone no longer need macOS's Local Network permission**, and no port of theirs is open on your network. (Cmd keys, KDE's clipboard and phone passkeys still do.)
- **macOS 15 or newer:** OrbStack 2.3, which Gnomac needs, no longer runs on macOS 14. OrbStack 2.3 is a normal update now, and what `brew install --cask orbstack` installs.

## 0.2.2 - 2026-12-23

**If you imported a Chrome profile with 0.2.1 or older:** that import copied Google's sign-in too, and Google could then sign you out,
on the Mac as well. Gnomac no longer copies Google accounts. Sign in to Google once in Linux; importing again leaves that sign-in alone.

**After updating, macOS may ask once whether Gnomac may find devices on your local network: choose Allow.** That is how the camera, microphone, clipboard and Cmd keys
reach Linux. If they stop working, Gnomac now says so and names the setting: System Settings → Privacy & Security → Local Network.

- **Chrome import:** passwords and bookmarks that Chrome keeps for your Google Account are imported too (they were silently missing). The result says what
  could not be brought along, and why.
- **T3 Code import** works again: T3 Code crashed when started hidden, and the import waited forever. The desktop has to be open for it.
- **No import can hang:** each has a time limit and says in plain words what went wrong.
- **SSH import:** a Mac config with `UseKeychain` no longer stops `ssh` in Linux.
- **KDE Plasma:** the window is named after its machine, so several KDE machines can be open at once.
- **KDE Plasma:** Telegram, and Flatpak apps like it, start from Plasma's menu right after they are installed (before, only once the machine had restarted).
- **The Mac's camera works in Linux Chrome and WhatsApp.** Until now websites found no camera there. The first time, Linux asks whether Chrome may use it. If you said no
  or closed that question: turn Mac Camera off and on in Gnomac and restart Chrome, and it asks again.
- **You can lock the Mac from the Linux desktop.** Control-Command-Q could do nothing while you worked in a Linux window, because macOS's shortcuts can be off there. Gnomac locks
  the Mac then, while it runs. Apple menu → Lock Screen can still do nothing there: switch to a Mac app first.
- **Trackpad:** swiping sideways with two fingers goes back and forward in Linux Chrome, as on the Mac, and scrolling runs on after you lift your fingers.
  On GNOME, scrolling also goes as far as your fingers do (it went ten times too far).
- **KDE Plasma closes in about 3 seconds instead of 18.** Every close, restart and power off waited 15 seconds, because Plasma waited for its on-screen keyboard. That keyboard is off now;
  to use it, choose it in System Settings → Virtual Keyboard.
- **GNOME opens 2 seconds sooner.**
- **GNOME no longer freezes now and then.** Its picture could stand still until you changed the size of the window.
- **Shared clipboard (KDE Plasma):** what you copy in Linux is on the Mac in a tenth of a second instead of up to 0.6, and a Mac copy goes to Linux as soon as you switch to it.
  A Mac app that is slow to hand over its copy no longer holds up the keyboard, and copied images no longer pile up in Gnomac's memory.
- **Camera and microphone no longer disappear.** After Linux's sound system had restarted, which opening GNOME does, Mac Camera and Mac Microphone were gone until you turned them off and on.
- **Your voice no longer crackles.** In about four of ten recordings the microphone had a short hole every 0.6 seconds, for as long as it was used, and it often started half a second late.
  Now it starts at once and has none. It reaches Linux about a fifth of a second after you speak, a tenth later than before.
- **Your voice stays in time.** After a hiccup, the microphone could stay up to half a second late for the rest of a call. And a new recording no longer begins with the end of the one before.
- **If Linux's sound system hangs,** the Mac's camera and microphone go off after a few seconds, and closing Linux no longer waits for it.
- **KDE Plasma rests while you can't see it.** With its window covered, minimized or the Mac locked, it went on drawing and could fill the Mac's graphics memory with several GB. Now it stops,
  and goes on when you look again. Sound, calls and downloads go on meanwhile; animations in web pages pause.
- **About 960 MB less disk space per machine:** no more texts in 90 languages for Flatpak apps (English and your Mac's languages stay), and no list of the world's IP addresses. Machines you have get smaller too.
- **Less work in the background:** the camera and microphone cost a quarter of a percent of a processor core while nothing uses them, instead of up to 9.
  With its window covered or closed, Gnomac itself uses about an eighth of the processor time it did with the window covered before.
- **GitHub import** on GNOME no longer waits minutes for a password store.
- **New: phone passkeys.** Sign in to websites in Linux Chrome with a passkey on your phone by scanning Chrome's QR code, as on the Mac. Off at first:
  Permissions → Phone Passkeys; macOS asks once for Bluetooth. The Mac listens only while Chrome waits for your phone, and passes on nothing but passkey
  messages. If Chrome is open when you turn it on, restart Chrome. Google Chrome only.

**Known limits**
- While Plasma can't be seen (covered, minimized, on another Space, the Mac locked), animations in web pages pause. Calls, sound and downloads go on.
- With a Linux window in front, Apple menu → Lock Screen can do nothing: use Control-Command-Q, or switch to a Mac app first.
- GNOME: if the Mac's clipboard was empty when you opened GNOME, something copied on the Mac *while GNOME is in front* (by a phone or a clipboard app) arrives only after you have
  switched to a Mac app and back. Copying in a Mac app and switching to GNOME works.
- Now and then Chrome finds no camera at its first try after it started; trying again works.
- Linux isn't told when the Mac changes something in a shared folder: reload (F5) an open Files or Dolphin window.
- Plasma's on-screen keyboard is off unless you choose it. Phone passkeys work in Google Chrome only.

Machines you have are updated after you agree to it.

## 0.2.1 - 2026-12-22

A reliability release: everything a full review of 0.2.0 found is fixed.

### Fixed
- **Update System failed every time.** It now updates Fedora, Flatpak apps and the setup, and deletes older
  `pre-update-…` snapshots only after all of that worked.
- **A machine you shut down could start again by itself** when Gnomac looked inside it. Looking never starts one now.
- **Switching between GNOME and KDE Plasma:** Cmd capture, camera, microphone, clipboard and status now follow the selected
  desktop's machine. Each desktop remembers its own machine, and Gnomac refuses to set one up for the other desktop.
- **KDE Plasma clipboard:** after copying a password on the Mac, copying your earlier text again now replaces it in
  Plasma. After a reconnect the newer copy wins, and big images no longer hold up the app.
- **KDE Plasma could show red and blue swapped** over the whole desktop. Its colors are right now.
- **KDE Plasma in other languages:** its window is found whatever language Plasma uses.
- **Control-Option-Command-F** leaves full screen again while Cmd as Super is on.
- **The window viewer** can be rebuilt when Fedora's repositories no longer have mutter's exact source: Gnomac then gets it from
  Fedora's build system and checks Fedora's signature. If it still can't be rebuilt, the rest of setup goes on.
- Cmd as Super works without the Screen Recording permission, and Cmd goes back to macOS as soon as the desktop closes.
- Keys and clipboard no longer stop while one of Gnomac's own questions is on screen.
- **Your settings inside Linux stay.** Dark style, text size and keyboard layout were reset to Gnomac's values at every launch;
  now Gnomac applies one only when you change it in Gnomac, also when the desktop starts with the machine. A Mac keyboard layout
  that Linux doesn't have leaves Linux's own alone.
- **Update System can't leave GNOME unable to open.** It builds the window viewer for the new GNOME first, and leaves GNOME at its
  version that time if that fails.
- **An app that can't be downloaded no longer stops setup or Update System.** Gnomac says so, and you can click Install again.
- When OrbStack or the machine doesn't answer, Gnomac says "unknown" instead of "not set up" or "closed".

### Better
- **A new logo, and a wallpaper of its own** in both desktops, light and dark. It is only the default: a wallpaper you chose stays,
  and you can pick any other in Linux's own settings. In Plasma the panel now follows Dark Style as well, also on machines you already have.
- **Telegram and WhatsApp in one click**, next to Chrome and T3 Code. Sign in by scanning a code with your phone. WhatsApp has no
  Linux app, so it is WhatsApp Web in a Chrome window of its own.
- **The Apps page is only about apps now:** each shows whether it is installed, installs in its own row, and can be removed again.
  Each desktop's machine has its own apps, and one you remove inside Linux stays removed.
  What comes from your Mac (Chrome profile, T3 Code settings, SSH keys, GitHub sign-in) has a page of its own, **Import**.
- Permissions and Sharing say what the camera, microphone and clipboard are doing, or why they can't.
- Only one setup or update of a machine runs at a time, also between the app and `gnomac` in a terminal.
- An update to Gnomac reruns only the setup steps whose code or files changed.

**After updating:** Gnomac asks once to update your machine's setup, which rebuilds GNOME's window viewer (about 20 seconds).
The desktop then restarts if it was open, so save work in open Linux apps first.

**Cmd as Super says "Waiting for you to allow Gnomac" though Accessibility is on?** That entry belongs to a copy with another
signature: 0.1.2 was signed differently from every version since, and so is one you built yourself. Remove Gnomac from the list
with −, then add it again.

**If you had a GNOME machine with a name of your own and switched to KDE Plasma in 0.2.0:** that version overwrote the name in
Gnomac's settings. The machine itself is untouched. To get it back, quit Gnomac, set `machine.gnome=<name>` in
`~/Library/Application Support/gnomac/settings` (add the line if it isn't there; `orb list` shows the name) and pick GNOME under
Desktop.

End-to-end runs: GNOME from a fresh machine 76 of 76 checks passed, KDE Plasma 115 of 115, GNOME upgraded from 0.1.6 and
from 0.2.0 60 of 60 each, KDE Plasma upgraded from 0.2.0 72 of 72, the app with both desktops 33 of 33. See [docs/e2e.md](https://github.com/sscarduzio/gnomac/blob/main/docs/e2e.md).

## 0.2.0 - 2026-12-22

### KDE Plasma as a second desktop
Pick it in Home → Quick Settings → **Desktop**, then click **Set Up KDE Plasma** (about 5–10 minutes). It gets its own
machine, so your GNOME one stays as it is and you can switch back at any time.

Plasma 6.8 runs on the Mac's GPU in a native window, like GNOME, with Cmd as Super, the Mac's keyboard layout, dark
style, large text, Mac folders, camera and microphone, full screen, and Shut Down / Restart from Plasma's own menu.

- **Shared clipboard:** text and images copy and paste between the Mac and Plasma while Gnomac is running. The Mac's
  clipboard is read only while a Linux window is in front, and copies a password manager marks as secret are not sent.
  Turn it off in Sharing → **Share Clipboard**.
- **Known limits:** one KDE machine's window at a time; without the Accessibility permission, Immersive Mode leaves a
  title strip at the top; closing Plasma while the Mac's screen sleeps takes a few seconds longer.

### Fixed in GNOME
- **Copying in some Linux apps emptied the Mac's clipboard** (for example `wl-copy` in a terminal). The copied text now
  arrives.

**After updating:** Gnomac asks once to update your GNOME machine's setup, which installs the clipboard fix. GNOME
restarts afterwards, so save work in open Linux apps first.

End-to-end runs from fresh machines: GNOME 31 of 31 checks passed, KDE Plasma 62 of 62. See
[docs/e2e.md](https://github.com/sscarduzio/gnomac/blob/main/docs/e2e.md).

## 0.1.6 - 2026-12-21

**After updating:** Gnomac 0.1.6 asks once to update the machine's setup. This time every setup step reruns once
(steps are now versioned by their own code), which takes from under a minute to about 3 minutes depending on the
extras installed; GNOME restarts afterwards, so save work in open Linux apps first. Later versions rerun only what changed.

### Safer bridges
- **Camera and microphone bridges now require the machine's token**, like the Cmd key bridge. Before, any OrbStack
  machine or container could feed "Mac Camera" / "Mac Microphone". One token (`~/.config/gnomac/bridge.token`, mode 600)
  now covers all three.
- Gnomac counts a bridge as connected only once the machine confirms it, gives Cmd back to macOS the moment the key
  connection drops, and a new connection replaces a stale one instead of being locked out.

### Steadier app
- **Never boots a stopped machine by itself**: status checks look again right before going inside it, and
  `gnomac set camera|mic` on a stopped machine only saves the setting (applied when GNOME next opens).
- **Lighter in the background**: status refreshes every 3 s while the window is visible or something is changing,
  every 30 s otherwise; a hung OrbStack query is stopped after 20 s.
- **Clear message when Fedora updates mutter**: the status says "Repair to rebuild the viewer" and Launch stops at once
  with that advice instead of waiting 90 s. If a setup recheck fails after Update System, the error names the
  `pre-update-…` snapshot to restore.
- Settings changed with `gnomac set` in a terminal are never overwritten by the app; settings are saved atomically.
- A click while something is running says what is running; an internal error no longer leaves the app stuck "busy".
- GNOME's saved graphics environment is refreshed from OrbStack each time GNOME opens.

### New-version check
- Once a day Gnomac asks GitHub (api.github.com, anonymous, nothing about you is sent) for the latest release, and
  Settings → Startup shows "Gnomac X is available" with a **Download** button. Turn off **Check for New Versions**
  there to stop the request.
- The "update the machine" prompt now appears only after an app update, not for drift on the same version.

### Imports
- Re-importing Chrome, T3 Code or SSH keeps your original `*.before-import` backup instead of replacing it with the
  previous import.

### Release and test rails (for maintainers)
- Releases fail unless signed with the Gnomac certificate (an ad-hoc build would reset everyone's permissions); the
  DMG checksum is computed after signing; signing keychains are always removed; actions pinned to commit SHAs; a DMG
  smoke test runs in CI and on release.
- Honest tests: the end-to-end harness fails on any failed check (its GPU test had been miscounting); new tests for
  Chrome's decryption, every embedded script's syntax, guest/Mac constants, step function hashing; rustfmt, a pinned
  Rust toolchain, shellcheck and ruff in CI; a weekly Fedora 44/45 canary builds the patched viewer and GPU layer.
- Code cleanup: one settings table, shared helpers, `gui/` split into modules, Accessibility code in `ax.rs`.

Full end-to-end run on 0.1.6 from a fresh machine: see [docs/e2e.md](https://github.com/sscarduzio/gnomac/blob/main/docs/e2e.md).

## 0.1.5 - 2026-12-21

- **Custom keyboard shortcuts, media and volume keys work** in GNOME (gnome-settings-daemon plugins now run in the session).
- **Autostart apps start at login** (`~/.config/autostart`, `/etc/xdg/autostart`).
- **No more AT-SPI "unit failed" errors** from GTK apps; **`wl-clipboard`** installed for terminal copy/paste.
- **No "Screen Lock disabled" notice**: the unused `gdm` service is turned off.
- **Existing machines update with one click**: when Gnomac 0.1.5 opens on a machine set up by an older version, it asks to update it (only the changed steps run, then GNOME restarts). Save work in open Linux apps first. Choosing *Later* keeps things as they are; *Repair* on the Machine page does it any time.
- New [user guide with screenshots](https://github.com/sscarduzio/gnomac/blob/main/docs/guide.md).

## 0.1.4 - 2026-12-21

- **Imports from the Mac:** T3 Code settings, SSH keys and hosts, and the GitHub CLI's sign-in.

## 0.1.3 - 2026-12-20

- **Permissions survive updates:** Gnomac is signed with a certificate of its own.
- The Chrome import guides you through Full Disk Access.

## 0.1.2 - 2026-12-20

- **Cmd as Super** in full screen.
- **Real macOS full screen**, and Control-Option-Command-F to switch it.
- **Chrome import:** sign-ins, passwords, bookmarks and history.
- **Update System:** takes a snapshot, then updates Fedora, Flatpak apps and the setup.
- **Fedora 45** for new machines. Shut Down and Restart work from GNOME's own menu, and Gnomac's settings open from GNOME.
- The camera and microphone run inside Gnomac, and only while a Linux app uses them.

## 0.1.1 - 2026-12-20

- GNOME never locks, blanks or sleeps by itself.
- The camera and microphone bridges start, stop and come back with the machine.
- The checksum file works with `shasum -c`, and the install steps describe Open Anyway.

## 0.1.0 - 2026-12-20

First release: a GNOME desktop from an OrbStack Fedora machine in one native Mac window.
