# End-to-end tests

They run on throwaway machines on a real Mac, with settings of their own (`GNOMAC_SUPPORT_DIR`), so your
machine and settings aren't touched. Build the app first: `scripts/bundle.sh`.

| Script | What it proves |
|---|---|
| `scripts/e2e.sh [machine]` | **Deletes the machine**, then: setup from zero and again, open, close, every check inside the machine, clipboard both ways, restart, `gnomac update`, that a stopped machine is never started by looking, and that the other desktop is refused. `GNOMAC_DESKTOP=kde` for KDE Plasma, which adds Restart, Log Out, and Shut Down through Plasma's own dialog |
| `scripts/e2e-import.sh <machine>` | Every import and every optional app, with a made-up Mac home (a throwaway profile written by the Mac's Chrome, an SSH key, a stand-in for GitHub's server): what was imported is read back through Chrome, T3 Code, `ssh` and `gh` in Linux; a second import; the app open, missing, dying at once or never answering; the desktop closed. Each app starts from its launcher, shows a window and stays, before and after its import |
| `scripts/e2e-agents.sh <machine>` | The coding agents and their desktop apps: installed, run in a login shell, with the desktop's own PATH and in the desktop's terminal; each app shows its window; no network; setup again and Update System; removed with the settings kept; the page itself, without a window: install and remove with one click, a cancelled question, Undo, one failing in the middle, a second click for only that one; each agent's command and desktop app removed by itself, the other still running; several in a terminal; reinstalled; removed inside Linux; a copy of the user's own left alone. Signs in nowhere. Takes no focus: the desktop runs on a screen nobody sees |
| `scripts/e2e-omarchy.sh [machine]` | **Deletes the machine** (`KEEP=1`: doesn't), then Omarchy: setup and again, open, close, checks inside, resizing, keys and scrolling, closing with unsaved work, clipboard, camera, microphone, its own Restart, Log Out and Shut Down, video decoded by the Mac's chip, installing and removing a program, a theme and font of your own kept, snapshots, rename, update |
| `scripts/e2e-keys.sh <machine> [LAYOUT...]` | The Mac's keyboard layouts: every key on 4 levels and after dead keys, what macOS says it types against what a program in Linux gets; Ctrl shortcuts with Russian; Linux follows a change while it runs; a broken layout file changes nothing |
| `scripts/e2e-passkey.sh <machine> <desktop>` | Phone passkeys through Gnomac's own connection, also after ssh is cut and Linux restarts: a made-up phone's Bluetooth message, made from the QR code Linux Chrome shows, is accepted; another phone's and anything else isn't; the Mac is told to listen only while Chrome waits; only Chrome sees the adapter. Takes no focus: Chrome runs in a GNOME without a screen |
| `scripts/e2e-camera.sh <machine>` | The switches for the Mac's camera and microphone, seen from real Chrome in Linux, with a picture and tone the engine makes up: off at first, on and off while Linux runs and while Chrome films |
| `scripts/e2e-app.sh <machine> <gnome\|kde> <Gnomac.app>` | The real app with a machine that is off: which of the two is in the Dock, "Gnomac Settings" from Linux and from the title bar, and what it does when Linux restarts, shuts down, or its window is killed |

Each ends with a count and exits non-zero when a check failed **or fewer checks ran than a complete run has**. Logs go to
`target/e2e/` and start with the commit, the app's version and the binary's checksum. `SKIP` lines name what couldn't run.
Pictures of the window come from the engine, so a locked Mac is no obstacle. `GNOMAC_DATA` and `GNOMAC_SHARE` keep a test's machines and
shared folder apart from yours. The camera's picture and the microphone's tone are made up, and the clipboard is a private one.

Give Omarchy's test machine more than 5 GB of memory (the app's own choice does on most Macs): with less, Omarchy doesn't start its hidden Chrome, and importing and passkeys are never tested against it.

Only the checks inside a machine that you already have and that runs (nothing is deleted): `scripts/e2e-verify-kde.sh <machine folder>`, and the same for `e2e-verify-omarchy.sh`

Without a Mac's screen, CI covers: the unit tests, the handshake (`test_sinkauth.py`) and clipboard rules
(`test_clip_sink.py`) of the machine's services, the DMG, and in Fedora containers everything setup compiles.

## Results: 0.3.2 on Gnomac's own engine, 2026-12-30
M1 Max, macOS 27.0.1, Fedora 45 and Omarchy on Arch Linux. Each machine was made from nothing in this run. Passed / failed:

| Run | GNOME | KDE Plasma | Omarchy |
|---|---|---|---|
| From nothing, with camera and microphone | [111 / 0](e2e/gnome-run.txt) | [110 / 0](e2e/kde-run.txt) | [122 / 0](e2e/omarchy-run.txt) |
| Imports and apps | [32 / 0](e2e/gnome-import.txt) | [32 / 0](e2e/kde-import.txt) | [27 / 0](e2e/omarchy-import.txt) |
| Phone passkeys | [23 / 0](e2e/gnome-passkey.txt) | [23 / 0](e2e/kde-passkey.txt) | [26 / 0](e2e/omarchy-passkey.txt) |
| Keyboard layouts | [20 / 0](e2e/gnome-keys.txt) | [20 / 0](e2e/kde-keys.txt) | [20 / 0](e2e/omarchy-keys.txt) |
| Coding agents | [94 / 0](e2e/gnome-agents.txt) | [94 / 0](e2e/kde-agents.txt) | has no such page |
| The app itself, its window and Linux's in the Dock | [17 / 0](e2e/gnome-app.txt) | [17 / 0](e2e/kde-app.txt) | not run |

- Again on 2026-12-31 with the engine file of a release, two fixes before 0.4.0, passed / failed: from nothing GNOME 113 / 0, KDE Plasma 112 / 0, Omarchy 124 / 0; imports 33 / 0, 33 / 0, 28 / 0.
  The last fix, closing Linux while it installs something, was checked by itself on GNOME and KDE Plasma.
- Skipped in GNOME: that a copy marked secret in Linux stays there (2 checks). The test has no program for GNOME that can mark one.
- The counts differ because the desktops do: Omarchy has checks for tiling, themes and its own menu, and no T3 Code settings or optional apps of Gnomac's.
- A file the Mac makes just after Linux looked for it was there after 0.8 s on all three; the check allows 1.5 s.
- Since then every run also checks that Linux doesn't get out of the shared folder through links. That was checked by itself on all three desktops, with the engine that has the fix.
- A GNOME and an Omarchy machine made by an older build of Gnomac (8ca568a, same version number, 15 of 17 and 8 of 10 steps current): both open, Gnomac asks whether to update them, and the update takes 2 to 3 s. The user's files, look, Chrome data, a program installed by hand and the settings stay, and the old snapshot can be restored. By hand; there is no script for it.

## Not covered
- The Keychain prompts of the Chrome and GitHub imports: the tests hand Gnomac made-up secrets instead (`GNOMAC_CHROME_SAFE_STORAGE`, `GNOMAC_GH_TOKEN`).
- The Mac's Bluetooth and a real phone for passkeys: by hand, before a release that changes them. Last on 2026-12-22, before Gnomac had its own engine (0.2.2, GNOME, Chrome 159, webauthn.io):
  registering a passkey on the phone worked, and so did signing in with it (the Mac heard the phone 7 s after the QR code appeared). With the phone's Bluetooth
  off, the same sign-in did not go through and nothing was passed on.
  The same day on KDE Plasma, on a machine in daily use that 0.2.1 had set up and 0.2.2 updated (4 s, 14 of 14 steps): signing in to a real Google account
  in Linux Chrome with the phone's passkey worked. Before that, the update was rehearsed on a throwaway 0.2.1 machine: Chrome's cookies, passwords, bookmarks and
  history and T3 Code's settings were the same afterwards, and restoring the snapshot brought the old state back.
  By hand because of macOS 27 (on 2026-12-30 the Mac heard nothing for 10 minutes): open the machine from Gnomac's window, not from Terminal, and sign in with the
  phone twice, with Gnomac's window open and with it closed. `log show --last 5m --predicate 'process == "bluetoothd" AND eventMessage CONTAINS "delivered"'` must not say 0.
- The Mac's swipes: the runs hand the window made-up ones (distance, back and forward). Real fingers by hand, before a release that changes scrolling: the same, and scroll a wide table, let a long page run on.
- Fedora 44: the canary builds everything for it; the end-to-end runs use the release new machines get.

## Found by these tests
| Bug | Effect | Fix |
|---|---|---|
| Fedora's container image has no `dbus-daemon` | GNOME settings step failed | added to packages; a rerun resumed at the failed step |
| A package with one download host (openh264) refused once | a whole setup failed | `dnf install` is tried three times |
| Two dconf services (`dbus-run-session gsettings` beside a running GNOME) each write the whole file | a wallpaper and a text size set by the test were gone after GNOME's next write | the tests write through the running GNOME's own bus, as its Settings app does |
| The app's picture (`applicationIconImage`) is changed in place | the Christmas logo changed in the Dock but not on Home while Gnomac ran | the view gets a copy |
| The session bus of a new machine starts before Flatpak is installed and never looks at its services | KDE: Telegram, and Flatpak apps like it, did not start from Plasma's menu ("The name is not activatable") until the machine restarted | Flatpak's services linked into `/usr/local/share/dbus-1/services` |
| Linux's desktop portal keeps a "no" about the camera, also when its question was only closed | no camera in Chrome and no question any more | switching Mac Camera off and on in Gnomac forgets it, and Linux asks again; a reconnect or a restart doesn't |
| The camera's and the microphone's services did not notice that the sound system had restarted, which opening GNOME does; the camera test restarted one of them itself | open GNOME after Gnomac had connected: no Mac Camera and no Mac Microphone in Linux until their switches were turned off and on | each looks after its own device and starts again without it; the test no longer helps |
| The camera's and microphone's services ended when PipeWire missed one answer | on a busy machine a device could be gone for a second or two | off on the Mac at once, a new start only after two in a row (`test_sinkauth.py` forces it) |
| Chrome's first look for a camera after it started ends now and then before PipeWire has shown it any (8 of 60 starts, with 0.2.1's service 8 of 60) | the page hears that there is no camera; its next try works | not ours: the test tries once more and prints a warning |
| KWin waited for its on-screen keyboard to end, which waited for a frame from KWin | every close of Plasma took 15 s | no on-screen keyboard unless chosen, and 3 s at most |
| The microphone's sound waited in a long queue that nothing emptied | after a hiccup the voice stayed up to 0.4 s late for the rest of the call, and a new recording began with the end of the one before | a short queue, only while an app records |
| `gh auth login` tries the keyring first | GNOME: the GitHub import waited minutes | gh keeps the sign-in in its own file (`--insecure-storage`) |
| T3 Code crashes when started hidden | its import waited forever | started in the open desktop, with a time limit |
| `UseKeychain` in a Mac's SSH config | Linux `ssh` refused the whole config | `IgnoreUnknown` |
