#!/bin/bash
# Is a GNOME machine what setup promises? Its desktop must be open. Prints "PASS|FAIL <what>: <evidence>" lines.
#   scripts/e2e-verify.sh <machine folder>     (runs itself in Linux, over ssh)
if [ $# = 1 ]; then
  F=$(cd "$(dirname "$0")" && pwd); cd "$1" || exit 1
  { echo "fonts() {"; cat "$F/fonts-check.sh"; echo "}; DNF=$(base64 < "$F/dnf-dbus-install.py" | tr -d '\n')"; cat "$F/e2e-verify.sh"; } |
    ssh -q -F /dev/null -i key -p "$(cat port)" -o IdentityAgent=none -o StrictHostKeyChecking=yes -o UserKnownHostsFile=known_hosts t@127.0.0.1 'cat >/tmp/e2e-verify; bash /tmp/e2e-verify'; exit
fi
BUS=/run/user/$(id -u); export XDG_RUNTIME_DIR=$BUS DBUS_SESSION_BUS_ADDRESS=unix:path=$BUS/bus GIO_USE_VFS=local
FAILS=0
r() { if eval "$2" >/dev/null 2>&1; then echo "PASS $1: $3"; else echo "FAIL $1: $3"; FAILS=$((FAILS + 1)); fi; }
call() { timeout 10 busctl --user call "$@" 2>&1; }
SH=$(pgrep -xu "$(id -u)" gnome-shell | head -1)
r "session: GNOME runs under desk, on the machine's screen" "systemctl is-active -q desk && [ -n '$SH' ] && systemctl status desk | grep -q gnome-session" "$(systemctl is-active desk), $(rpm -q gnome-shell mutter | xargs)"
r "session: settings daemons and AT-SPI registry run (custom shortcuts, media keys)" "pgrep -xu $(id -u) gsd-media-keys && pgrep -xu $(id -u) at-spi2-registr" "gsd-media-keys, at-spi2-registryd"
r "session: the Shell's own Power Off works" "[ \"\$(call org.gnome.SessionManager /org/gnome/SessionManager org.gnome.SessionManager CanShutdown)\" = 'u 3' ] && [ \"\$(gsettings get org.gnome.shell always-show-log-out)\" = true ]" "CanShutdown $(call org.gnome.SessionManager /org/gnome/SessionManager org.gnome.SessionManager CanShutdown)"
r "screen: drawn by the Mac's GPU" "sudo -n grep -q libvulkan_virtio /proc/$SH/maps && sudo -n ls -l /proc/$SH/fd | grep -q renderD128" "zink on Venus: $(sudo -n grep -oE 'libvulkan_[a-z]+' /proc/"$SH"/maps | sort -u | xargs)"
KIDS=$(for p in $(pgrep -P "$SH"); do sudo -n grep -qz '^LD_PRELOAD=' /proc/$p/environ && ps -o comm= $p; done | xargs)
r "screen: picture timing is in GNOME (hold.c) and in nothing it starts" "sudo -n grep -q libgnomac-hold-gnome /proc/$SH/maps && [ -z '$KIDS' ] && ! journalctl -b -o cat --no-pager | grep -q 'cannot be preloaded'" "$(rpm -q mutter), started by it: $(pgrep -P "$SH" -l | cut -d' ' -f2 | xargs) ${KIDS:+with it: $KIDS}"
SC=$(timeout 10 gdctl show 2>&1 | grep -i scale | head -1 | grep -oE '[0-9.]+')
r "screen: Retina scale 2" "[ '${SC%.0}' = 2 ]" "scale $SC"
EX=$(timeout 10 gnome-extensions info gnomac@gnomac 2>&1 | sed -n 's/^ *State: //p')
r "session: Gnomac's extension is on" "[ '$EX' = ACTIVE ]" "${EX:-not there}"
r "settings: launcher and Quick Settings button for Gnomac's settings" "[ -f ~/.local/share/applications/gnomac-settings.desktop ] && [ -f /opt/gnomac/open.py ] && grep -q open.py /opt/gnomac/gnome-ext/gnomac@gnomac/extension.js" "gnomac-settings.desktop, open.py"
r "quiet first start: no welcome tour, no lock notice" "[ \"\$(gsettings get org.gnome.shell welcome-dialog-last-shown-version)\" != \"''\" ] && [ -f ~/.local/share/gnome-shell/lock-warning-shown ]" "welcome-dialog-last-shown-version, lock-warning-shown"
FT=$(fonts 2>&1); r "fonts: every language shows as text, those of last resort only fill gaps" "[ \"\$FT\" = 'every script has a font' ]" "$FT"
r "video: the Mac's chip is offered for VP9 and H.264" "V=\$(vainfo --display drm 2>&1); grep -q VP9Profile0 <<<\"\$V\" && grep -q H264High <<<\"\$V\" && rpm -q libavcodec-freeworld" "$(vainfo --display drm 2>&1 | sed -n 's/.*Driver version: //p')"
SINK=$(timeout 5 pactl get-default-sink); VOL=$(timeout 5 wpctl get-volume @DEFAULT_AUDIO_SINK@)
r "sound: a real sound card, volume 100%" "[[ '$SINK' == alsa_output* && '$VOL' == 'Volume: 1.00' ]]" "$SINK, $VOL"
r "security: SELinux enforces" "[ \"\$(getenforce)\" = Enforcing ]" "$(getenforce)"
AVC=$(sudo -n journalctl -b -o cat --no-pager | grep 'avc:  denied' | sed -E 's/.*(\{[^}]*\}).*comm=("[^"]*").*scontext=([^ ]*).*tcontext=([^ ]*).*tclass=(.*)/\1 \2 \3 \4 \5/' | sort | uniq -c)
r "security: SELinux had nothing to refuse" "[ -z \"\$AVC\" ]" "${AVC:-none}"
LK=$(for k in "desktop.screensaver lock-enabled" "desktop.screensaver idle-activation-enabled" "desktop.lockdown disable-lock-screen" "desktop.session idle-delay" "settings-daemon.plugins.power idle-dim" "settings-daemon.plugins.power sleep-inactive-ac-type"; do echo "$(gsettings get org.gnome.$k)/$(gsettings writable org.gnome.$k)"; done | xargs)
r "no lock, dim, blank or sleep, whatever the user's settings say" "[ \"\$LK\" = 'false/false false/false true/false uint32 0/false false/false nothing/false' ]" "$LK"
call org.gnome.ScreenSaver /org/gnome/ScreenSaver org.gnome.ScreenSaver Lock >/dev/null; loginctl lock-sessions; sleep 2
LOCK=$(call org.gnome.ScreenSaver /org/gnome/ScreenSaver org.gnome.ScreenSaver GetActive)
r "no lock: even an app asking for it gets none" "[ -n '$LOCK' ] && [ '$LOCK' != 'b true' ] && [ \"\$(loginctl show-session \$(loginctl show-user $(id -u) -p Display --value) -p LockedHint --value)\" = no ]" "$LOCK"
r "secrets: a passwordless keyring answers" "timeout 10 busctl --user call org.freedesktop.secrets /org/freedesktop/secrets org.freedesktop.Secret.Service Unlock ao 1 /org/freedesktop/secrets/collection/login | grep -qF 'collection/login\" \"/\"'" "$(call org.freedesktop.secrets /org/freedesktop/secrets org.freedesktop.Secret.Service Unlock ao 1 /org/freedesktop/secrets/collection/login), $(ps -o comm= -p "$(busctl --user status org.freedesktop.secrets 2>/dev/null | sed -n 's/^PID=//p')" 2>/dev/null)"
r "trust: polkit allows admin actions, dnf's too" "pkcheck --action-id org.freedesktop.timedate1.set-timezone --process \$\$ && pkcheck --action-id org.rpm.dnf.v0.rpm.execute_trusted_transaction --process \$\$" "pkcheck yes"
NET=$(python3 -c 'from gi.repository import Gio; m=Gio.NetworkMonitor.get_default(); print(type(m).__name__, int(m.get_connectivity()))')
r "software: apps see the network as online" "grep -q ' 4$' <<<'$NET'" "$NET (4 = full), NetworkManager $(systemctl is-active NetworkManager)"
r "network: the Mac's names, and big packets out" "resolvectl dns | grep -q 192.168.127.1 && ip route show dev eth0 default | grep -q 'advmss 65480'" "$(ip route show dev eth0 default)"
r "software: Flathub, with the Mac's GPU for its apps" "flatpak remotes --user | grep -q flathub && ls ~/.local/share/flatpak/extension/org.freedesktop.Platform.GL.host/aarch64/*/lib/libvulkan_virtio.so" "$(flatpak config --user --get languages)"
SW=$(for k in allow-updates download-updates; do echo "$(gsettings get org.gnome.software $k)/$(gsettings writable org.gnome.software $k)"; done | xargs)
r "updates: GNOME Software has no offline updates or upgrade banner" "[ '$SW' = 'false/false false/false' ]" "$SW"
BG=$(for k in picture-uri picture-uri-dark; do echo "$(gsettings get org.gnome.desktop.background $k) $(gsettings writable org.gnome.desktop.background $k)"; done | xargs)
r "wallpaper: Gnomac's by default, light and dark, and the user can change it" "[ '$BG' = 'file:///usr/share/backgrounds/gnomac/gnomac-light.svg true file:///usr/share/backgrounds/gnomac/gnomac-dark.svg true' ]" "$BG"
MT=$(for m in image/jpeg image/png image/webp application/pdf video/mp4 text/plain inode/directory; do printf '%s=%s ' $m "$(XDG_CURRENT_DESKTOP=GNOME xdg-mime query default $m)"; done)
r "files: every common type has its own app, not the browser" "! grep -qE '= |chrome|firefox' <<<\"\$MT\"" "$MT"
S=$(sed -n 's/^file:\/\/\(.*\) Gnomac on the Mac$/\1/p' ~/.config/gtk-3.0/bookmarks)
r "files: the Mac's folder, in the sidebar too, can be written" "mountpoint -q '$S' && touch '$S/.e2e' && rm '$S/.e2e'" "$S"
W=/opt/gnomac/gnome; r "clipboard: Gnomac's service runs, copy and paste inside GNOME" "systemctl --user is-active -q mac-clip && printf gnomac-clip | timeout 10 $W/wl-copy && [ \"\$(timeout 10 $W/wl-paste -n)\" = gnomac-clip ]" "round trip"
r "closing: the engine finds gnomac-quit" "command -v gnomac-quit" "$(readlink /usr/local/bin/gnomac-quit)"
rpm -q sl >/dev/null && sudo -n dnf remove -y -q sl >/dev/null 2>&1; base64 -d <<<"$DNF" > /tmp/dnf-dbus.py
r "apps: a small one from Fedora, as GNOME Software installs it" "timeout 300 python3 /tmp/dnf-dbus.py sl && rpm -q sl" "sl through dnf5daemon as $(id -un), no sudo"
FAILED=$({ systemctl --failed --plain --no-legend; systemctl --user --failed --plain --no-legend; } | awk '{print $1}' | xargs)
r "no service has failed" "[ -z '$FAILED' ]" "${FAILED:-none}"
CR=$(sudo -n coredumpctl list --no-legend --since "$(uptime -s)" 2>/dev/null | awk '{print $NF, $0}' | cut -c1-150)
r "no program has crashed" "[ -z \"\$CR\" ]" "${CR:-none}"
echo "e2e-verify: $FAILS check(s) failed"; exit $((FAILS > 0))
