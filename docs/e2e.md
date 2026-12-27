# End-to-end tests

They run on throwaway machines on a real Mac with OrbStack, with settings of their own (`GNOMAC_SUPPORT_DIR`), so your
machine and settings aren't touched. Build the app first: `scripts/bundle.sh`.

| Script | What it proves |
|---|---|
| `scripts/e2e.sh [machine]` | **Deletes the machine**, then: setup from zero and again, open, close, every check inside the machine, clipboard both ways, restart, `gnomac update`, that a stopped machine is never started by looking, and that the other desktop is refused. `GNOMAC_DESKTOP=kde` for KDE Plasma, which adds Restart, Log Out, and Shut Down through Plasma's own dialog |
| `scripts/e2e-upgrade.sh <old tag> <machine>` | A machine set up by an older Gnomac: noticed, upgraded while running and while stopped, every check inside afterwards, settings made in Linux kept, one switched while it was stopped applied, and still opening after an update that failed |
| `scripts/e2e-import.sh <machine>` | Every import and every optional app, with a made-up Mac home (a throwaway profile written by the Mac's Chrome, an SSH key, a stand-in for GitHub's server): what was imported is read back through Chrome, T3 Code, `ssh` and `gh` in Linux; a second import; the app open, missing, dying at once or never answering; the desktop closed. Each app starts from its launcher, shows a window and stays, before and after its import |
| `scripts/e2e-agents.sh <machine>` | The coding agents and their desktop apps: installed, run in a login shell, with the desktop's own PATH and in the desktop's terminal; each app shows its window; no network; setup again and Update System; removed with the settings kept; the page itself, without a window: install and remove with one click, a cancelled question, Undo, one failing in the middle, a second click for only that one; each agent's command and desktop app removed by itself, the other still running; several in a terminal; reinstalled; removed inside Linux; a copy of the user's own left alone. Signs in nowhere. Takes no focus: the desktop runs on a screen nobody sees |
| `scripts/e2e-omarchy.sh [machine]` | **Deletes the machine** (`KEEP=1`: doesn't), then Omarchy: setup and again, open, close, checks inside, clipboard, camera, microphone, its own Restart, Log Out and Shut Down, update |
| `scripts/e2e-passkey.sh <machine>` | Phone passkeys: a made-up phone's Bluetooth message, made from the QR code Linux Chrome shows, is accepted; another phone's and anything else isn't; the Mac is told to listen only while Chrome waits; only Chrome sees the adapter. Takes no focus: Chrome runs in a GNOME without a screen |
| `scripts/e2e-camera.sh <machine>` | The Mac's camera and microphone in Linux Chrome itself: made-up colours and a tone go in where Gnomac sends the Mac's, a page in Chrome gets them out, started from its launcher, WhatsApp's, or neither. Linux's question about the camera: allowed, denied, left open, and the way back. The Mac is told when the camera is in use and when not. Takes no focus: the machine's desktop runs on a screen nobody sees. Also part of `e2e.sh` and `e2e-upgrade.sh`, never skipped |
| `scripts/e2e-bridges.sh <machine>` | The services behind the camera and the microphone, with a made-up picture and tone: apps come and go, the Mac reconnects, the sound system hangs, dies and comes back, and the desktop opens, closes and opens again after Gnomac connected; how late the sound is, before and after the Mac stalled; what they cost while idle. |
| `scripts/e2e-swipe.sh <machine>` | Two fingers on the trackpad, made up: a sideways swipe goes back and forward in Linux Chrome, a wide table scrolls instead, scrolling runs on after the fingers lift, a mouse wheel stays a wheel. `STOCK=1` shows the same without Gnomac's fix. Takes no focus: everything runs in a compositor without a screen |
| `scripts/e2e-hidden.sh <KDE machine>` | With you, on an unlocked Mac: it says when to lock the Mac, cover or minimize Plasma's window or change Space, goes on by itself, and sees that Plasma stops drawing, goes on by itself and takes no more graphics memory. |
| `scripts/e2e-screen.sh` | Only what a locked Mac skips in the runs above, on the machines they left, then `e2e-app.sh`. Nobody at the Mac, Gnomac closed |
| `scripts/e2e-app.sh <GNOME machine> <KDE machine>` | The real app with two running machines: keys, clipboard, camera and microphone follow the selected one; the clipboard is read only with Linux in front; Plasma's Shut Down with the app hidden stays shut down; Log Out |

Each ends with a count and exits non-zero when a check failed **or fewer checks ran than a complete run has**. Logs go to
`target/e2e/` and start with the commit, the app's version and the binary's checksum. `SKIP` lines name what couldn't run:
GNOME draws nothing and has no keyboard focus while the Mac's screen is locked, so frame rates, the overview, GNOME's
clipboard and the front-window checks need an unlocked screen, and the app needs its macOS permissions (camera,
microphone, Accessibility). They take the focus while they run.

Only the checks inside a machine, on one you already have (nothing is deleted):
`{ echo "GNOMAC_REPO='$PWD'"; cat scripts/e2e-verify.sh; } | orbctl run -m <machine> bash -s`

Without a Mac's screen, CI covers: the unit tests, the handshake (`test_sinkauth.py`) and clipboard rules
(`test_clip_sink.py`) of the machine's services, the DMG, and in Fedora containers everything setup compiles.

## Results: 0.2.2, 2026-12-23
The runs in the table: build 77e3774, with the Mac locked. What they skipped ran on an unlocked Mac with build 9b6243a; nothing inside the machines changed between the two, or since. The app's own test ran on the final build, 62ba13f.

| Run | Passed | Failed | Skipped |
|---|---|---|---|
| GNOME from zero, with camera and services ([log](e2e/gnome-zero-e2e-run.txt)) | 113 | 0 | 5 |
| KDE Plasma from zero, with camera and services ([log](e2e/kde-zero-e2e-run.txt)) | 153 | 0 | 5 |
| GNOME, upgrade from 0.2.1 ([log](e2e/gnome-up-e2e-upgrade.txt)) | 70 | 0 | 3 |
| KDE Plasma, upgrade from 0.2.1 ([log](e2e/kde-up-e2e-upgrade.txt)) | 81 | 0 | 5 |
| Imports and apps, GNOME ([log](e2e/gnome-zero-e2e-import.txt)) | 38 | 0 | 0 |
| Imports and apps, KDE Plasma ([log](e2e/kde-zero-e2e-import.txt)) | 38 | 0 | 0 |
| Phone passkeys, GNOME ([log](e2e/gnome-zero-e2e-passkey.txt)) | 15 | 0 | 0 |
| Phone passkeys, KDE Plasma ([log](e2e/gnomac-kde-e2e-passkey.txt)) | 15 | 0 | 0 |
| Trackpad swipes, GNOME ([log](e2e/gnome-zero-e2e-swipe.txt)) | 9 | 0 | 0 |
| Trackpad swipes, KDE Plasma ([log](e2e/gnomac-kde-e2e-swipe.txt)) | 9 | 0 | 0 |
| The app with two machines, final build ([log](e2e/app-022-run.txt)) | 36 | 0 | 0 |

- The skipped checks, on the unlocked Mac ([log](e2e/screen-run.txt)): 26 of 27 passed. The last, copying from the Mac to GNOME, failed on the test: it copied with GNOME in front (see
  OrbStack's empty clipboard, below). Copying as people do, it passed 5 of 5.
- By hand, on build 0dad1ce with KDE Plasma: Control-Command-Q locks the Mac, two fingers go back in Chrome, and the Mac's camera works in Google Meet and goes off afterwards.
- Camera, 8 runs more on each of four machines: 32 of 32 passed; in 16 of them Chrome found no camera at its first try and found it a second later.
- Plasma hidden for a minute, as on a locked Mac: calls, sound, timers and clocks go on; animations, GTK and GL programs that wait for the screen pause.
- GNOME against 0.2.1 on one machine: opens in 1.6 s instead of 3.8; closing (0.16 s), frame rate (62 a second), memory and processor time when idle are the same.

## Results: 0.2.1, 2026-12-22
M1 Max, macOS 27, OrbStack 2.3.0, Fedora 45. The machines are deleted afterwards.

| Run | Passed | Failed | Skipped |
|---|---|---|---|
| GNOME from zero ([log](e2e/gnomac-e2e-run.txt)) | 76 | 0 | 0 |
| KDE Plasma from zero ([log](e2e/gnomac-kde-e2e-run.txt)) | 115 | 0 | 0 |
| GNOME, upgrade from 0.1.6 ([log](e2e/up016-e2e-upgrade.txt)) | 60 | 0 | 0 |
| GNOME, upgrade from 0.2.0 ([log](e2e/up020-e2e-upgrade.txt)) | 60 | 0 | 0 |
| KDE Plasma, upgrade from 0.2.0 ([log](e2e/up020kde-e2e-upgrade.txt)) | 72 | 0 | 0 |
| The app with two machines ([log](e2e/app-run.txt)) | 33 | 0 | 0 |

## Not covered
- The Keychain prompts of the Chrome and GitHub imports: the tests hand Gnomac made-up secrets instead (`GNOMAC_CHROME_SAFE_STORAGE`, `GNOMAC_GH_TOKEN`).
- The Mac's Bluetooth and a real phone for passkeys: by hand, before a release that changes them. Last on 2026-12-22 (0.2.2, GNOME, Chrome 159, webauthn.io):
  registering a passkey on the phone worked, and so did signing in with it (the Mac heard the phone 7 s after the QR code appeared). With the phone's Bluetooth
  off, the same sign-in did not go through and nothing was passed on.
  The same day on KDE Plasma, on a machine in daily use that 0.2.1 had set up and this version updated (4 s, 14 of 14 steps): signing in to a real Google account
  in Linux Chrome with the phone's passkey worked. Before that, the update was rehearsed on a throwaway 0.2.1 machine: Chrome's cookies, passwords, bookmarks and
  history and T3 Code's settings were the same afterwards, and restoring the snapshot brought the old state back.
- A real trackpad: macOS lets no program play one for OrbStack's window. By hand, before a release that changes scrolling: swipe back and forward in Linux Chrome, scroll a wide table, let a long page run on.
- Real key presses through the event tap: `keys::tests` covers every rule, the scripts only the connection.
- Fedora 44: the canary builds everything for it; the end-to-end runs use the release new machines get.

## Found by these tests
| Bug | Effect | Fix |
|---|---|---|
| Fedora's container image has no `dbus-daemon` | GNOME settings step failed | added to packages; a rerun resumed at the failed step |
| `sudo` in the launcher opened a logind session | GNOME left its systemd unit: Close did nothing, the next Open crashed (status 134) | sudoers `!pam_session` for `unshare` |
| rtkit shares its uid across OrbStack machines (one kernel), so its self-imposed NPROC limit is exhausted by another machine's rtkit | every RealtimeKit call hung 25 s; GNOME's window took 111 s | rtkit `--no-limit-resources`; 12 s now |
| OrbStack 2.3.0 sets `PIPEWIRE_RUNTIME_DIR`/`PULSE_SERVER` to its own audio proxy in `orb` shells | `wpctl` hung in tests | tests use the session's PipeWire |
| A renamed viewer patch stayed in `/opt/gnomac/mdk` | both versions applied, viewer build failed | the assets step clears old `*.patch` files |
| GLib 2.90 (Fedora 45) asks systemd-resolved whether the network is up | GNOME Software queued installs forever | GLib's netlink monitor |
| A package with one download host (openh264) refused once | a whole setup failed | `dnf install` is tried three times |
| OrbStack offers the 10-bit format AB30 to Wayland clients but shows it with red and blue swapped (`weston-simple-dmabuf-egl -f 0x30334241`) | all of Plasma in wrong colors, whenever KWin draws the frame itself | the Vulkan layer hides that format from KWin; a check looks at the picture on the Mac |
| Two dconf services (`dbus-run-session gsettings` beside a running GNOME) each write the whole file | a wallpaper and a text size set by the test were gone after GNOME's next write | the tests write through the running GNOME's own bus, as its Settings app does |
| The app's picture (`applicationIconImage`) is changed in place | the Christmas logo changed in the Dock but not on Home while Gnomac ran | the view gets a copy |
| systemd-coredump records nothing in an OrbStack machine | "no crashes" always passed | the check looks for services killed by a signal, after making one |
| The session bus of a new machine starts before Flatpak is installed and never looks at its services | KDE: Telegram, and Flatpak apps like it, did not start from Plasma's menu ("The name is not activatable") until the machine restarted | Flatpak's services linked into `/usr/local/share/dbus-1/services` |
| Chrome's feature was misspelled (`WebRTC…` for `WebRtcPipeWireCamera`), which Chrome ignores silently; the tests looked at the camera only outside Chrome | no Mac camera in Linux Chrome or WhatsApp, ever | the right name, also in Chrome's saved settings; `chrome-features.sh` looks for each name in Chrome, weekly too; `e2e-camera.sh` |
| Linux's desktop portal keeps a "no" about the camera, also when its question was only closed | no camera in Chrome and no question any more | switching Mac Camera off and on in Gnomac forgets it, and Linux asks again; a reconnect or a restart doesn't |
| The camera's and the microphone's services did not notice that the sound system had restarted, which opening GNOME does; the camera test restarted one of them itself | open GNOME after Gnomac had connected: no Mac Camera and no Mac Microphone in Linux until their switches were turned off and on | each looks after its own device and starts again without it; the test no longer helps |
| OrbStack answers a frame of a window that can't be seen at once, and keeps its buffer until the window closes; KWin then draws 60 a second | a locked Mac with Plasma open: graphics memory grew by 6 GB in 47 s with something moving, and from 6.4 to 17 GB in five hours with nothing open. Closing Plasma gave it back within 20 s | `guest/kde/hidden.c` lets KWin wait until the window is seen |
| OrbStack tells when a frame was shown by Linux's raw clock, which drifts away from the one KWin reads it by | KDE slower and slower the longer OrbStack runs: after 6 hours the clocks were 79 ms apart, and animations and video had 4 to 15 frames a second instead of 60. Every test had run soon after a start | `guest/kde/hidden.c` sets the time right (60 again, same clocks); `test_hidden.sh`; the smoothness check says how far apart the clocks were |
| The first version of that also held frames that were seen and only replaced by newer ones | on a machine without a Mac's screen (the camera test) Plasma stood still after its first picture | only frames that nobody asked to follow are held, and only on OrbStack's display |
| Opening the desktop switches off a service that a 0.2.1 machine doesn't have yet | with the upgrade put off, the desktop did not open | a missing service is no reason to stop |
| The camera's and microphone's services ended when PipeWire missed one answer | on a busy machine a device could be gone for a second or two | off on the Mac at once, a new start only after two in a row (`test_sinkauth.py` forces it) |
| GNOME's own viewer (mutter-devkit) lost the shell's request for a next frame when it came while a frame was under way; also in 0.2.1 | GNOME stood still until its window was resized: about once in 25 starts of Chrome in the camera test, where the picture looked black | `guest/mdk/0006-mdk-keep-the-next-frame-request.patch`; logged: 1 of 1 such requests stopped it before, 0 of 3 with the patch |
| Chrome's first look for a camera after it started ends now and then before PipeWire has shown it any (8 of 60 starts, with 0.2.1's service 8 of 60) | the page hears that there is no camera; its next try works | not ours: the test tries once more and prints a warning |
| OrbStack passes no Mac copies to a window opened while the Mac's clipboard was empty, until the next switch to it (also with 0.2.1) | only a copy made with GNOME in front is missed, by a clipboard app or a phone, say; copying in a Mac app and switching works | not ours: the test copies with Finder in front, as people do |
| KWin waited for its on-screen keyboard to end, which waited for a frame from KWin | every close of Plasma took 15 s | no on-screen keyboard unless chosen, and 3 s at most |
| The microphone's sound waited in a long queue that nothing emptied | after a hiccup the voice stayed up to 0.4 s late for the rest of the call, and a new recording began with the end of the one before | a short queue, only while an app records |
| KWin in a window, and GNOME's viewer, drop that a scroll came from fingers and when they lifted; the viewer also multiplies its distance by ten | no swipe back in Chrome, no scrolling that runs on; on GNOME far too fast, and quick scrolls were lost | `guest/kde/scroll.c`, loaded into KWin; a patch to the viewer |
| `gh auth login` tries the keyring first | GNOME: the GitHub import waited minutes | gh keeps the sign-in in its own file (`--insecure-storage`) |
| T3 Code crashes when started hidden | its import waited forever | started in the open desktop, with a time limit |
| `UseKeychain` in a Mac's SSH config | Linux `ssh` refused the whole config | `IgnoreUnknown` |
| A typo in the KDE window's title fix | every KDE machine's window had the same title | corrected |
