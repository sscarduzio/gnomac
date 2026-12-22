# shellcheck shell=bash
# Runs inside the machine (piped by scripts/e2e.sh): checks the three promises of a finished setup.
# Prints "PASS|FAIL <what>: <evidence>" lines.
# orb shells point PipeWire/Pulse clients at OrbStack's own audio proxy; GNOME and its apps use the session's
# PipeWire in /run/user/<uid>, which is what these checks are about.
unset PIPEWIRE_RUNTIME_DIR PULSE_SERVER
# gsettings under dbus-run-session would activate gvfs, whose FUSE daemon keeps `orb run`'s output open (hang)
export GIO_USE_VFS=local
FAILS=0
r() { if eval "$2" >/dev/null 2>&1; then echo "PASS $1: $3"; else echo "FAIL $1: $3"; FAILS=$((FAILS + 1)); fi; }
DESK=$(cat ~/.config/gnomac/desktop)  # gnome | kde, written by setup
r "setup marked the machine's desktop" "[ '$DESK' = gnome ] || [ '$DESK' = kde ]" "${DESK:-nothing}"
SH=$(pgrep -xu "$(id -u)" "$([ "$DESK" = kde ] && echo plasmashell || echo gnome-shell)" | head -1)
echo "desktop: $DESK, shell pid: ${SH:-none}"
r "shell runs on the GPU" "[ -n '$SH' ] && grep -q renderD128 <(ls -l /proc/$SH/fd) && ! tr '\0' '\n' < /proc/$SH/environ | grep -q LIBGL_ALWAYS_SOFTWARE" "renderD128 open, no LIBGL_ALWAYS_SOFTWARE"
r "uint8 text fix loaded in the shell" "grep -q liborb_uint8_layer /proc/$SH/maps" "liborb_uint8_layer.so mapped"
if [ "$DESK" = gnome ]; then
r "patched viewer bind-mounted" "pgrep -f /usr/libexec/mutter-devkit && [ \"\$(cat /opt/gnomac/mdk/mutter-devkit.version)\" = \"\$(rpm -q --qf '%{VERSION}-%{RELEASE}' mutter-devkit)\" ]" "viewer built for $(rpm -q mutter-devkit)"
r "viewer: Gnomac title-bar buttons (settings, full screen), opaque title bar" "grep -aq 'emblem-system-symbolic' /opt/gnomac/mdk/mutter-devkit && grep -aq 'background-color: #1d1d20' /opt/gnomac/mdk/mutter-devkit" "0003 patch: Gnomac buttons + opaque title bar"
r "session: settings daemons and AT-SPI registry run (custom shortcuts, media keys)" "pgrep -xu \"\$(id -u)\" gsd-media-keys && pgrep -xu \"\$(id -u)\" at-spi2-registr" "started by session-manager.py"
fi
# The uint8 layer exists for orbstack/orbstack#2851: 8-bit index draws render nothing. idx8 draws with them in the
# session's GPU environment, with and without the layer. "bug still there" means the layer is still needed.
# Counts failing draws, or "error" when the test itself didn't run: no compiler/binary, no GL context, or the
# control draw (no index buffer) failing. A missing binary must never read as "0 failing draws".
[ -f /usr/include/EGL/egl.h ] || sudo -n dnf install -y -q libglvnd-devel >/dev/null 2>&1
rm -f /tmp/og-idx8
cc -O1 -o /tmp/og-idx8 "$GNOMAC_REPO/scripts/idx8.c" -lEGL -lGLESv2 || echo "idx8: cc failed"
# shellcheck disable=SC1090 # the session's own environment, written by setup
idx8() { (set -a; . ~/.config/gnomac/session.env; set +a; env "$@" /tmp/og-idx8 2>&1); }
draws() { if grep -q '^glDrawArrays .* ok ' <<<"$1"; then grep -c '^glDraw.* FAIL ' <<<"$1"; else echo error; fi; }
O8=$(idx8); O8OFF=$(idx8 ORB_FIX_UINT8_DISABLE=1)
I8=$(draws "$O8"); I8OFF=$(draws "$O8OFF")
[ "$I8" = error ] && echo "idx8 with the layer:" && echo "$O8"
[ "$I8OFF" = error ] && echo "idx8 without the layer:" && echo "$O8OFF"
r "gpu: 8-bit index draws work with the uint8 layer" "[ '$I8' = 0 ]" "$I8 failing draws"
r "gpu: OrbStack's uint8 bug still there (layer still needed)" "[ '$I8OFF' -gt 0 ]" "$I8OFF failing draws without the layer; 0 would mean OrbStack fixed it"
# Power Off / Restart / Log Out answer through guest/session-manager.py on the Shell's bus (the clicks themselves stop
# the machine, so they are tested by hand: docs/e2e.md)
if [ "$DESK" = gnome ]; then
SB=$(tr '\0' '\n' < /proc/$SH/environ 2>/dev/null | sed -n 's/^DBUS_SESSION_BUS_ADDRESS=//p')
CS=$(DBUS_SESSION_BUS_ADDRESS=$SB timeout 5 gdbus call --session -d org.gnome.SessionManager -o /org/gnome/SessionManager -m org.gnome.SessionManager.CanShutdown 2>&1)
r "power: Power Off / Restart answered (session-manager stand-in)" "[ '$CS' = '(uint32 3,)' ]" "CanShutdown -> $CS"
r "quiet first start: no welcome tour, no lock notice" "[ \"\$(gsettings get org.gnome.shell welcome-dialog-last-shown-version)\" != \"''\" ] && [ -f ~/.local/share/gnome-shell/lock-warning-shown ]" "welcome-dialog-last-shown-version set (999 by default), lock-warning-shown"
r "power: Log Out shown" "[ \"\$(gsettings get org.gnome.shell always-show-log-out)\" = true ]" "always-show-log-out"
r "settings: Gnomac Settings launcher and Quick Settings button" "[ -f ~/.local/share/applications/gnomac-settings.desktop ] && DBUS_SESSION_BUS_ADDRESS=$SB gdbus call --session -d org.gnome.Shell -o /org/gnome/Shell -m org.gnome.Shell.Extensions.GetExtensionInfo gnomac@gnomac | grep -q \"'state': <1.0>\"" "launcher + gnomac@gnomac enabled"
fi
VOL=$(timeout 5 wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null); SINK=$(timeout 5 pactl get-default-sink 2>/dev/null)
for _ in 1 2 3 4 5; do [ "$SINK" = auto_null ] || break; sleep 1; SINK=$(timeout 5 pactl get-default-sink 2>/dev/null); done  # sound started just now
r "sound: OrbStack card is the default sink" "echo '$SINK' | grep -q orbsnd" "$SINK"
r "sound: volume 100%" "echo '$VOL' | grep -qx 'Volume: 1.00'" "$VOL"
Q=$(pw-metadata -n settings 0 clock.min-quantum 2>/dev/null | grep -o "value:'[0-9]*'")
r "sound: min quantum 2048" "echo \"$Q\" | grep -q 2048" "$Q"
python3 -c 'import math,sys; sys.stdout.buffer.write(b"".join(int(8000*math.sin(2*math.pi*440*i/48000)).to_bytes(2,"little",signed=True) for i in range(48000)))' > /tmp/og-tone.raw
r "sound: 1 s tone plays through PipeWire" "timeout 10 pw-cat --playback --raw --format s16 --rate 48000 --channels 1 /tmp/og-tone.raw" "pw-cat exit 0"
if [ "$DESK" = gnome ]; then
r "trust: polkit allows dnf transactions without a prompt" "pkcheck --action-id org.rpm.dnf.v0.rpm.execute_trusted_transaction --process \$\$" "pkcheck yes"
fi
r "trust: polkit allows other admin actions (timezone)" "pkcheck --action-id org.freedesktop.timedate1.set-timezone --process \$\$" "pkcheck yes"
r "trust: login keyring exists, no password" "[ -f ~/.local/share/keyrings/login.keyring ] && [ \"\$(cat ~/.local/share/keyrings/default)\" = login ]" "login.keyring default"
if [ "$DESK" = gnome ]; then
LK=$(dbus-run-session sh -c 'for k in "screensaver lock-enabled" "screensaver idle-activation-enabled" "lockdown disable-lock-screen" "session idle-delay"; do set -- $k; echo "$(gsettings get org.gnome.desktop.$1 $2)/$(gsettings writable org.gnome.desktop.$1 $2)"; done; echo "$(gsettings get org.gnome.settings-daemon.plugins.power idle-dim)/$(gsettings writable org.gnome.settings-daemon.plugins.power idle-dim)"' | tr '\n' ' ')
r "trust: never locks, blanks or sleeps (locked system defaults)" "[ \"$LK\" = 'false/false false/false true/false uint32 0/false false/false ' ]" "$LK"
SW=$(dbus-run-session sh -c 'for k in allow-updates download-updates; do echo "$(gsettings get org.gnome.software $k)/$(gsettings writable org.gnome.software $k)"; done' | tr '\n' ' ')
r "updates: GNOME Software has no offline updates or upgrade banner" "[ \"$SW\" = 'false/false false/false ' ] && ! sudo -n dnf5 offline status 2>/dev/null | grep -qi 'reboot'" "$SW"
fi
NM=$(tr '\0' '\n' < /proc/"$SH"/environ | grep ^GIO_USE_NETWORK_MONITOR)
NET=$(env ${NM:+"$NM"} python3 -c 'from gi.repository import Gio; m=Gio.NetworkMonitor.get_default(); print(type(m).__name__, int(m.get_connectivity()))')
r "software: apps see the network as online" "echo '$NET' | grep -q ' 4$'" "$NET (4 = full)"
r "software: NetworkManager off" "! systemctl is-active -q NetworkManager" "$(systemctl is-active NetworkManager)"
r "flatpak: Flathub remote + Venus driver" "flatpak remotes --user | grep -q flathub && ls ~/.local/share/flatpak/extension/org.freedesktop.Platform.GL.host/aarch64/*/lib/libvulkan_virtio.so" "GL.host extension present"
if [ "$DESK" = gnome ]; then
gn() { DBUS_SESSION_BUS_ADDRESS=$SB timeout 5 gdbus call --session "$@"; }
ov() { gn -d org.gnome.Shell -o /org/gnome/Shell -m org.freedesktop.DBus.Properties.Get org.gnome.Shell OverviewActive; }
setov() { gn -d org.gnome.Shell -o /org/gnome/Shell -m org.freedesktop.DBus.Properties.Set org.gnome.Shell OverviewActive "<$1>" >/dev/null; for _ in 1 2 3 4 5 6; do sleep 1; [[ $(ov) == *"$1"* ]] && break; done; }
idle() { gn -d org.gnome.Mutter.IdleMonitor -o /org/gnome/Mutter/IdleMonitor/Core -m org.gnome.Mutter.IdleMonitor.GetIdletime | grep -oE '[0-9]+' | tail -1; }
bridge_key() { bash "$GNOMAC_REPO/scripts/bridge-key.sh" "$@"; }
sleep 3; bridge_key; I1=$(idle); bridge_key 56; I2=$(idle)
r "keys: a key sent through the bridge reaches GNOME" "[ '${I1:-0}' -ge 3000 ] && [ '${I2:-99999}' -lt 2000 ]" "GNOME's idle time $I1 ms (connected, no key) -> $I2 ms (key)"
# The overview only opens and closes while frames are drawn: not while the Mac's screen sleeps
setov false; O0=$(ov); setov true; O1=$(ov); setov false
if [ "$O0" != "$O1" ]; then
  O1=$(ov); bridge_key 56; sleep 1; O2=$(ov); r "keys: Option toggles the overview" "[ '$O1' != '$O2' ]" "OverviewActive $O1 -> $O2"
else echo "SKIP keys: Option toggles the overview: GNOME draws no frames (is the Mac's screen asleep?) [1 checks]"; fi
r "keys: overlay key is Option" "[ \"\$(dbus-run-session gsettings get org.gnome.mutter overlay-key)\" = \"'Alt_L'\" ]" "Alt_L"
fi
if [ "$DESK" = gnome ]; then
r "files: Mac Home bookmark" "grep -q 'Mac Home' ~/.config/gtk-3.0/bookmarks" "$(cat ~/.config/gtk-3.0/bookmarks)"
fi
if [ "$DESK" = gnome ]; then
BGS=$(dbus-run-session sh -c 'for k in picture-uri picture-uri-dark; do echo "$(gsettings get org.gnome.desktop.background $k) $(gsettings writable org.gnome.desktop.background $k)"; done' | tr '\n' ' ')
r "wallpaper: Gnomac's by default, light and dark, and the user can change it" "[ \"\$BGS\" = \"'file:///usr/share/backgrounds/gnomac/gnomac-light.svg' true 'file:///usr/share/backgrounds/gnomac/gnomac-dark.svg' true \" ]" "$BGS"
else
r "kwin: the layer that keeps red and blue apart is loaded" "sudo -n grep -q liborb_uint8 /proc/\$(pgrep -x kwin_wayland)/maps" "mapped"
BGS=$(sed -n 's/^Image=//p' ~/.config/plasma-org.kde.plasma.desktop-appletsrc | sort -u)
r "wallpaper: Gnomac's by default" "[ \"\$BGS\" = file:///usr/share/wallpapers/Gnomac/ ]" "$BGS"
fi
DL=$(python3 -c 'from gi.repository import GLib; print(GLib.get_user_special_dir(GLib.UserDirectory.DIRECTORY_DOWNLOAD), GLib.get_user_special_dir(GLib.UserDirectory.DIRECTORY_DOCUMENTS))')
r "files: Downloads and Documents are the Mac's" "[ \"\$DL\" = \"/Users/\$USER/Downloads /Users/\$USER/Documents\" ]" "$DL"
r "autostart: unit enabled + linger" "systemctl --user is-enabled -q gnomac-session && [ \"\$(loginctl show-user \$(id -un) -p Linger --value)\" = yes ]" "enabled"
# GNOME Software installs RPMs by calling dnf5daemon-server over D-Bus as the user; polkit decides. Same calls here.
if [ "$DESK" = gnome ]; then
rpm -q sl >/dev/null && sudo -n dnf remove -y -q sl >/dev/null 2>&1
r "software: non-root RPM install over D-Bus (GNOME Software's path)" "timeout 300 python3 \"\$GNOMAC_REPO/scripts/dnf-dbus-install.py\" sl && rpm -q sl" "package sl installed as $(id -un) via dnf5daemon, no sudo"
fi
# shellcheck disable=SC1091
[ "$DESK" != kde ] || . "$GNOMAC_REPO/scripts/e2e-verify-kde.sh"
if rpm -q google-chrome-stable >/dev/null; then
  CF=$(bash "$GNOMAC_REPO/scripts/chrome-features.sh" 2>&1); r "chrome: it knows every feature we switch on" "bash \"\$GNOMAC_REPO/scripts/chrome-features.sh\"" "$(xargs <<<"$CF")"
fi
# Crashes: systemd-coredump records nothing here (the kernel hands dumps to OrbStack's VM, not to the machine), so look
# for services and apps that died of a signal. First one of our own, to know that such a death is seen.
crashed() { journalctl --user -b --no-pager -o cat | grep -E "code=(dumped|killed), status=[0-9]+/(SEGV|ABRT|BUS|ILL|FPE|TRAP|SYS)|Failed with result 'core-dump'"; grep -aE 'Segmentation fault|Aborted|core dumped' "/run/user/$(id -u)/gnomac-session.log"; }
XDG_RUNTIME_DIR=/run/user/$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus systemd-run --user --quiet --wait --unit "gnomac-e2e-crash-$$" python3 -c 'import os; os.abort()' 2>/dev/null; sleep 1
r "crashes: a crash would be noticed" "crashed | grep -q 'gnomac-e2e-crash-$$'" "our own test crash"
CR=$(crashed | grep -v gnomac-e2e-crash | sort | uniq -c | head -5); r "crashes: none this boot" "[ -z \"\$CR\" ]" "${CR:-none}"
echo "e2e-verify: $FAILS check(s) failed"
exit $((FAILS > 0))
