# Open base (experiment)

Gnomac without OrbStack: a Linux machine on [libkrun](https://github.com/libkrun/libkrun), its whole screen in one Mac window.
Not part of any release, not supported, and this branch shares no history with `main`.

Linux draws on the Mac's GPU (Venus, virglrenderer, KosmicKrisp). The memory it drew into is what the window shows: no copies, no RDP or VNC.

| Works | Where |
|---|---|
| Screen, keyboard, mouse, size follows the window | `win.m`, `resize.sh` |
| Sound, and the microphone, on only while a program records | libkrun patch, `sound-check.sh`, `mic-check.sh` |
| The Mac's video chip for VP9 and H.264, in Firefox and Google Chrome. Fedora's ffmpeg has no H.264 for the chip: the setup adds RPM Fusion's free repository and its `libavcodec-freeworld` (10 MB to download) for Firefox. Fedora's Chromium decodes in software | libkrun patches, `video/`, `video-check.sh` |
| Clipboard, text and pictures | `clip.m`, `clip.sh` |
| A Mac folder in Linux | `SHARE=folder ./go.sh`, `files.sh` |
| Servers in Linux open at the same port of the Mac's `localhost`, by themselves; the Mac's own are at `host.docker.internal` in Linux; the Mac's VPN and name servers | `ports.sh`, `net.sh` (in Linux), `net-check.sh` |
| The Mac's camera as a USB webcam, on only while a program uses it | `camera.m`, `camera-setup.sh`, `camera-check.sh` |
| The Mac's sleep: Linux carries on, its clock is set right | `clip.m`, `sleep.sh` |
| Flat-shaded drawing, compared with Mesa's software renderer | Mesa patches, `flat.sh` |
| Timers on time (0.1 ms) | libkrun patch, `timers.c` |

`app-bundle.sh` makes `Gnomac Next.app` in this folder: double-click it and KDE is there in about 11 seconds. Everything it runs is inside (38 MB); the Linux disk is not: it looks for `vm/` in `~/Library/Application Support/Gnomac Next/` (a copy of this folder's will do) and says so when there is none. `app-check.sh` starts it without access to Homebrew or this folder. It needs the macOS version it was built on, or newer.

While there is no desktop the window shows a splash (`splash.m`) with what we are waiting for. View > Show Boot Messages shows Linux's own text instead, and is remembered. Closing the window shuts Linux down first; programs there ask about unsaved work.

Power on an M1 Max, full-screen KDE at 3600x2260, against Gnomac's KDE on OrbStack (6 pairs, backlight left out, 95 % interval):

| | OrbStack | Open base | Difference |
|---|---|---|---|
| Still screen | 6.9 W | 6.7 W | -0.2 ± 0.6 W, undecided |
| Whole screen repainted at 60/s | 12.9 W | 12.6 W | -0.3 ± 0.9 W, undecided |
| 4K60 VP9 in Firefox | 17.8 W | 13.5 W | -4.3 ± 0.5 W |

Missing: IPv6 to the outside, ports under 1024 and those of containers started as root on the Mac's `localhost` (use `podman` without `sudo`), HEVC and 10-bit video, newer OpenGL than 3.3 claimed over 2.1.

`setup.sh` makes everything from a fresh clone: the libraries (`patches/*/BASE` names each repository and commit, the patches go on top, in `dep/`) and the Linux disk (`vm/`, Fedora 45 with KDE). `go.sh` builds what changed and starts it, `stop.sh` stops it.

## Licence

GNU GPL, version 2 or later ([LICENSE](LICENSE)), as Gnomac itself. The app also holds libkrun and gvproxy (Apache-2.0, changed: `patches/libkrun`, `patches/gvproxy`), virglrenderer and Mesa's KosmicKrisp (MIT, changed: `patches/`), SPIRV-Tools and the Vulkan loader (Apache-2.0), libepoxy (MIT) and the EDK2 firmware (BSD-2-Clause-Patent). Because of the Apache-2.0 parts the app as a whole is passed on under GPL version 3, which "or later" allows. What is in `patches/` stays under each project's own licence. All texts are in `licences/` (made by `licences.sh`) and in the app's menu.
