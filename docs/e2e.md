# End-to-end test, 2026-12-21 (Gnomac 0.1.6 release candidate: all six hardening phases)

Host: M1 Max, macOS 27, OrbStack 2.3.0. Machine `gnomac-e2e`, created from zero by the run.
Reproduce: `./scripts/bundle.sh && scripts/e2e.sh gnomac-e2e` (it **deletes** the named machine first).
Only the in-machine checks, on an existing machine (nothing deleted): `orbctl run -m <machine> bash -c "GNOMAC_REPO=$PWD bash scripts/e2e-verify.sh"`.
`GNOMAC_REPO` is required: without it the GPU and RPM-install checks can't find their helpers and report false FAILs.
Full log: [e2e/gnomac-e2e-run.txt](e2e/gnomac-e2e-run.txt). `scripts/e2e.sh` writes to `target/e2e/` and exits
non-zero on any failed step or check; curated results are copied here by hand. The machine is deleted afterwards.

## Timings (run from zero, 19:05, Fedora 45, extras Chrome and T3 Code)
| Step | Time |
|---|---|
| Create the Fedora 45 machine | 5 s |
| Install GNOME desktop packages (dnf) | 83 s (network-bound) |
| Install build tools | 19 s |
| Copy assets, build Vulkan layer | 1 s |
| Build patched viewer from Fedora's mutter SRPM | 13 s |
| All other steps | 2 s |
| Optional extras: Google Chrome, T3 Code | 26 s + 24 s |
| **Setup total** | **173 s** |
| Setup again (idempotent: every step "(done)") | 1 s |
| Open GNOME; close, then reopen | under 1 s each (window really gone in between) |
| GNOME back after `orbctl restart` (autostart) | 12 s |

Also on this code: the weekly Fedora canary (`canary.yml`) passed for Fedora 44 and 45, and an existing machine
upgraded from 0.1.5 reran all 14 steps in 41 s (step versions now hash each step's own code).

## Checks inside the machine: all PASS (28 checks, plus the run's own steps: 29 passed, 0 failed)
GPU index draws (`scripts/idx8.c`): 0 failing with the uint8 layer, 2 failing without it (UNSIGNED_BYTE from a
buffer and from a client array), so OrbStack's bug is still there and the layer still needed. The earlier log here
showed "6 failing draws" both ways: `grep -c FAIL` also counted the "SOME FAILED" summary line, and 5 failing
draws means the control draw (no index buffer) failed too, i.e. no working GL in that environment, which the
harness reported as a count. It now reports that as an error (and a missing binary or failed compile too); not
reproduced on this run.
GPU text (Shell on renderD128, uint8 layer mapped, patched viewer for the installed mutter), sound (OrbStack card
default sink, volume 1.00, quantum 2048, a tone plays), trust (polkit yes for dnf and timezone, passwordless
login keyring that stores and returns a secret, lockdown), Software (GNetworkMonitor full, NetworkManager off,
an RPM installed as the user over D-Bus through dnf5daemon, which is GNOME Software's path), Flathub + Venus,
Option overlay key, Mac Home bookmark, Downloads/Documents = the Mac's folders (`GLib.get_user_special_dir`), autostart.

Screenshot, GNOME with text drawn on the GPU: ![GNOME](e2e/shots/gnomac-e2e-gnome.png)
The app: ![home](e2e/shots/app-page0.png) ![apps](e2e/shots/app-page1.png) ![permissions](e2e/shots/app-page2.png)
![machine](e2e/shots/app-page5.png) ![startup](e2e/shots/app-page6.png), and the older single-window UI during setup ![setup](e2e/shots/app-during-setup.png)

## Preferences (after the UI redesign)
| Check | Result |
|---|---|
| `gnomac set dark on`, `set large-text on` | applied live in 0.5 s / 0.2 s: `color-scheme 'prefer-dark'`, `text-scaling-factor 1.25`; keyboard `[('xkb','fi+mac')]` from the Mac's Finnish layout |
| Viewer rebuild for the fullscreen patch (`setup` rerun) | 13 s, only the changed steps ran |
| `gnomac fullscreen` in, then out (live, viewer SIGUSR1) | 0.08 s each; window 1280×846 → 1800×1130 at (0,39) → back; GNOME's mode 2560×1600 → 3600×2260 @2× → back |
| Cmd capture helper (`mac-keys`, from the Mac with the token) | wrong token: dropped, nothing injected (`scripts/test_sinkauth.py` covers the handshake for all three bridges in CI); Alt tap: overview opens; dropped connection: held keys released ("client gone"). The Mac-side tap needs your Accessibility grant and real keys, so it is covered by `keys::tests` (8 cases), not e2e. |
| `gnomac update` | snapshot `pre-update-…`, dnf + flatpak, setup recheck: 78 s first run; three runs keep the last 2 snapshots; no staged offline transaction afterwards |
| `set immersive on`, close, open | GNOME window 1800×1130 at (0,39): macOS full screen ![immersive](e2e/shots/gnomac-e2e-immersive-dark.png) |
| `gnome-backgrounds` added | Adwaita wallpaper after the next launch (it was a plain blue) |

## Bridges
- Mic, guest side: a synthetic 440 Hz PCM stream from the Mac to `gnomac-e2e.orb.local:5601` became the default
  source "Mac Microphone"; `pw-record` from it got peak 12000 = the amplitude sent. PASS.
- Capture runs inside Gnomac (no CamBridge helper since 0.1.2), on demand. Checked by hand on the user's Mac:
  the camera light stays off with the switch on; linking a viewer to "Mac Camera" sends "in use", the Mac streams
  (~3.3 MB/s, 15 fps), and unlinking turns the camera off again. GNOME Camera (Snapshot) opens and shows live video
  at ~15 fps. Mic: `pw-record` from "Mac Microphone" toggles in use / idle on the guest side.
- Same bridges, measured with the earlier standalone scripts (same helper and guest units): camera ~201 ms end to
  end, Mac 6% / guest 9% CPU; microphone exactly 48 kHz, 322 ms acoustic round trip, Mac 4.6% / guest ~1% CPU.
- On/off is saved (`camera=`/`mic=` in the settings file) and the Mac side is brought back when Gnomac opens or
  GNOME launches; stopping the machine stops the Mac side; a running wl-iosurface bridge on the same port is
  refused with a message. Checked: `set mic off` saves `mic=0` and disables the guest unit; `on` was not run here
  (it shows the permission prompt).

## Bugs found by these runs and fixed
| Bug | Effect | Fix |
|---|---|---|
| Fedora's container image has no `dbus-daemon` | GNOME settings step failed | added to packages; a rerun resumed at the failed step |
| `sudo` in the launcher opened a logind session | GNOME left its systemd unit: Close did nothing, the next Open crashed (status 134) | sudoers `!pam_session` for `unshare` |
| rtkit shares its uid across OrbStack machines (one kernel), so its self-imposed NPROC limit is exhausted by another machine's rtkit | every RealtimeKit call hung 25 s; GNOME window took 111 s | rtkit `--no-limit-resources`; 12 s now |
| OrbStack 2.3.0 sets `PIPEWIRE_RUNTIME_DIR`/`PULSE_SERVER` to its own audio proxy in `orb` shells | `wpctl` hung in tests (GNOME's apps are unaffected: their env has no such variables) | tests use the session's PipeWire |
| `orbctl` and `orb` are the same binary but parse args by name | `orbctl -m M bash` is an error | `orbctl run -m M` |
| A renamed viewer patch stayed in `/opt/gnomac/mdk` | both versions applied, viewer build failed | the assets step clears old `*.patch` files |
| Viewer build failed once with no output | — | ERR traps name the failing command; `dnf download` retried |


## Fedora 45 trial (2026-12-20, throwaway machines, since deleted)

OrbStack's catalog stops at Fedora 44, so two routes were tried. Both ran the full setup and passed all 20 checks
([route A](e2e/fedora45-route-a.txt), [route B](e2e/fedora45-route-b.txt)): GNOME 51.2, mutter-devkit 51.2, Mesa 26.3.2.

| | Route A: in-place upgrade | Route B: imported image |
|---|---|---|
| How | clone a Fedora 44 Gnomac machine, `dnf --releasever=45 distro-sync --allowerasing`, restart | `fedora:45` Docker image + the catalog machine's 210 packages + OrbStack's `/etc` pieces (networkd `eth0.network`, `sudoers.d/orbstack`, LXC presets, `resolv.conf` → `/run/orbstack/resolv.conf`, user 501 in `orbstack`/`wheel`/`video`/`render`/`input`), packed as `_orbstack/v1/config.json` + `rootfs/`, `orbctl import` |
| Worked | yes, 4 min upgrade | yes, after fixing three format details (hardlink and PAX paths, root ownership, DNS link) |
| Viewer patches on mutter 51 | apply, viewer builds in 20 s | same |
| GPU, sound, input (key helper), full-screen toggle | pass | pass |

Fedora 45 needed one change, now in Gnomac for every release: GLib 2.90 checks connectivity through
systemd-resolved, which OrbStack machines don't run, and reported "local only", so GNOME Software queued installs.
The session now uses GLib's netlink monitor (`GIO_USE_NETWORK_MONITOR=netlink`). Also seen: after a mutter update,
a session started before setup rebuilds the viewer keeps the stock viewer (no title, 0 Hz) until GNOME is reopened.

With the uint8 Vulkan layer switched off, GNOME Shell's overview still showed its text on both releases, but that
screen just didn't hit an 8-bit index draw: `scripts/idx8.c` (drawing with `GL_UNSIGNED_BYTE` indices) still gets
nothing without the layer, so orbstack/orbstack#2851 is not fixed and the layer stays. e2e now runs idx8 with and
without the layer, so a fix in OrbStack shows up as a failing "bug still there" check.

## GNOME, 0.2.0 candidate (2026-12-22)
`scripts/e2e.sh`, from zero, with the changed window viewer: **31 passed, 0 failed** ([log](e2e/gnomac-e2e-run.txt)).
By hand: text copied on the Mac pastes in GNOME, and back.

## KDE Plasma (2026-12-21, throwaway machine `gnomac-kde-e2e`)
`GNOMAC_DESKTOP=kde scripts/e2e.sh`, from zero: **62 passed, 0 failed** ([log](e2e/kde-run.txt)). Setup took 329 s with
Chrome and T3 Code. Besides the checks GNOME has, it covers the clipboard both ways (`scripts/e2e-clip.sh`, on a private
pasteboard), a JPG opening in Gwenview, frame rate, no lock screen, and Restart and Shut Down from Plasma.

![KDE Plasma in Gnomac](e2e/kde-plasma.png)

The frame-rate check, and GNOME's "Option toggles the overview" (skipped otherwise), need the Mac's screen awake.
