# End-to-end test, 2026-12-20

Host: M1 Max, macOS 27, OrbStack 2.3.0. Machine `og-e2e` (new; the user's `wlgpu` was not touched).
Reproduce: `./scripts/bundle.sh && scripts/e2e.sh og-e2e` (it **deletes** the named machine first).
Full log: [e2e/og-e2e-run.txt](e2e/og-e2e-run.txt).

## Timings (final from-zero run, 11:35)
| Step | Time |
|---|---|
| Delete old machine | 5 s |
| Create Fedora 44 machine | ~4 s |
| Install GNOME desktop packages (dnf) | 508 s (network-bound: 286 s in an earlier run) |
| Install build tools | 25 s |
| Copy assets, build Vulkan layer | < 1 s |
| Build patched viewer from Fedora's mutter SRPM | 16 s |
| All other steps | 2 s |
| **Setup total** | **555 s** |
| Setup again (idempotent: every step "(done)") | 0.5 s |
| Open GNOME (window up and in front) | 4 s |
| Close, then reopen | 0 s + 3 s (window really gone in between) |
| GNOME back after `orbctl restart` (autostart) | 12 s |
| Snapshot | 0.05 s |
| Optional extras: Google Chrome, T3 Code | see below |

## Checks inside the machine: 18/18 PASS
GPU text (Shell on renderD128, uint8 layer mapped, patched viewer for the installed mutter), sound (OrbStack card
default sink, volume 1.00, quantum 2048, a tone plays), trust (polkit yes for dnf and timezone, passwordless
login keyring that stores and returns a secret, lockdown), Software (GNetworkMonitor full, NetworkManager off,
an RPM installed as the user over D-Bus through dnf5daemon, which is GNOME Software's path), Flathub + Venus,
Option overlay key, Mac Home bookmark, autostart.

Screenshot, GNOME with text drawn on the GPU: ![GNOME](e2e/shots/og-e2e-gnome.png)
The app: ![app](e2e/shots/app-ready.png) and during setup ![setup](e2e/shots/app-during-setup.png)

## Bridges
- Mic, guest side: a synthetic 440 Hz PCM stream from the Mac to `og-e2e.orb.local:5601` became the default
  source "Mac Microphone"; `pw-record` from it got peak 12000 = the amplitude sent. PASS.
- Mac side (CamBridge capture) and the camera: not run, because the first use shows macOS's camera/microphone
  permission prompt for "CamBridge", which is the user's click. Manual check: tick "Mac microphone" and
  "Mac camera" in the app, click Allow, then record in GNOME Sound settings / open Snapshot.

## Bugs found by these runs and fixed
| Bug | Effect | Fix |
|---|---|---|
| Fedora's container image has no `dbus-daemon` | GNOME settings step failed | added to packages; a rerun resumed at the failed step |
| `sudo` in the launcher opened a logind session | GNOME left its systemd unit: Close did nothing, the next Open crashed (status 134) | sudoers `!pam_session` for `unshare` |
| rtkit shares its uid across OrbStack machines (one kernel), so its self-imposed NPROC limit is exhausted by another machine's rtkit | every RealtimeKit call hung 25 s; GNOME window took 111 s | rtkit `--no-limit-resources`; 12 s now |
| OrbStack 2.3.0 sets `PIPEWIRE_RUNTIME_DIR`/`PULSE_SERVER` to its own audio proxy in `orb` shells | `wpctl` hung in tests (GNOME's apps are unaffected: their env has no such variables) | tests use the session's PipeWire |
| `orbctl` and `orb` are the same binary but parse args by name | `orbctl -m M bash` is an error | `orbctl run -m M` |
| Viewer build failed once with no output | — | ERR traps name the failing command; `dnf download` retried |

`wlgpu`'s own launcher has the same sudo-session and rtkit issues (not changed: it is the user's machine).
