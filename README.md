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
| Timers on time (0.1 ms) | libkrun patch, `timers.c` |

Missing: sleep and wake, HEVC and 10-bit video, newer OpenGL than 3.3 claimed over 2.1.

`patches/*/BASE` names each library's repository and commit; the patches go on top, in `dep/`. `go.sh` builds and starts.
There is no script yet that makes the Linux disk (`vm/`, a Fedora 45 cloud image) or sets up `dep/` from scratch.
