# Open base (experiment)

Gnomac without OrbStack: a Linux machine on [libkrun](https://github.com/libkrun/libkrun), its whole screen in one Mac window.
Not part of any release, not supported, and this branch shares no history with `main`.

Linux draws on the Mac's GPU (Venus, virglrenderer, KosmicKrisp). The memory it drew into is what the window shows: no copies, no RDP or VNC.

| Works | Where |
|---|---|
| Screen, keyboard, mouse, size follows the window | `win.m`, `resize.sh` |
| Sound | libkrun patch, `sound-check.sh` |
| The Mac's video chip for VP9 and H.264, in Firefox and Chrome as shipped | libkrun patches, `video/` |
| Clipboard, text and pictures | `clip.m`, `clip.sh` |
| A Mac folder in Linux | `SHARE=folder ./go.sh`, `files.sh` |
| Camera and microphone path, with made-up data | `media/` |
| The Mac's sleep: Linux carries on, its clock is set right | `clip.m`, `sleep.sh` |
| Timers on time (0.1 ms) | libkrun patch, `timers.c` |

Power on an M1 Max, full-screen KDE at 3600x2260, against Gnomac's KDE on OrbStack (6 pairs, backlight left out, 95 % interval):

| | OrbStack | Open base | Difference |
|---|---|---|---|
| Still screen | 6.4 W | 6.9 W | +0.5 ± 0.8 W, undecided |
| Whole screen repainted at 60/s | 12.8 W | 14.2 W | +1.5 ± 0.5 W |
| 4K60 VP9 in Firefox | 18.1 W | 14.9 W | -3.3 ± 1.0 W |

Missing: HEVC and 10-bit video, newer OpenGL than 3.3 claimed over 2.1.

`patches/*/BASE` names each library's repository and commit; the patches go on top, in `dep/`. `go.sh` builds and starts.
There is no script yet that makes the Linux disk (`vm/`, a Fedora 45 cloud image) or sets up `dep/` from scratch.
