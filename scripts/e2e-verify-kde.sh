#!/bin/bash
# Is a KDE machine what setup promises? Its desktop must be open. Prints "PASS|FAIL <what>: <evidence>" lines.
#   scripts/e2e-verify-kde.sh <machine folder>     (runs itself in Linux, over ssh)
if [ $# = 1 ]; then
  F=$(cd "$(dirname "$0")" && pwd)/${0##*/}; cd "$1" || exit 1; exec ssh -q -F /dev/null -i key -p "$(cat port)" -o IdentityAgent=none -o StrictHostKeyChecking=yes -o UserKnownHostsFile=known_hosts t@127.0.0.1 bash -s <"$F"
fi
BUS=/run/user/$(id -u); export XDG_RUNTIME_DIR=$BUS DBUS_SESSION_BUS_ADDRESS=unix:path=$BUS/bus GIO_USE_VFS=local
FAILS=0
r() { if eval "$2" >/dev/null 2>&1; then echo "PASS $1: $3"; else echo "FAIL $1: $3"; FAILS=$((FAILS + 1)); fi; }
WD=$(systemctl --user show-environment | sed -n 's/^WAYLAND_DISPLAY=//p'); export WAYLAND_DISPLAY=${WD:-none}
r "session: Plasma runs under desk" "systemctl is-active -q desk && systemctl --user is-active -q plasma-kwin_wayland plasma-plasmashell" "$(systemctl is-active desk) on $WD"
SUP=$(timeout 10 qdbus-qt6 org.kde.KWin /KWin org.kde.KWin.supportInformation 2>&1); GL=$(sed -n 's/^OpenGL renderer string: //p' <<<"$SUP")
r "screen: drawn by the Mac's GPU" "grep -q 'Venus' <<<\"\$GL\"" "$GL"
r "screen: Retina scale 2" "grep -qx 'Scale: 2' <<<\"\$SUP\"" "$(grep -E '^(Geometry|Scale|Refresh Rate):' <<<"$SUP" | xargs)"
r "screen: picture timing is in KWin (hold.cpp)" "sudo -n grep -q libgnomac-hold /proc/\$(pgrep -x kwin_wayland)/maps" "$(rpm -q kwin)"
r "video: the Mac's chip is offered for VP9 and H.264" "V=\$(vainfo --display drm 2>&1); grep -q VP9Profile0 <<<\"\$V\" && grep -q H264High <<<\"\$V\" && rpm -q libavcodec-freeworld" "$(vainfo --display drm 2>&1 | sed -n 's/.*Driver version: //p')"
SINK=$(timeout 5 pactl get-default-sink); VOL=$(timeout 5 wpctl get-volume @DEFAULT_AUDIO_SINK@)
r "sound: a real sound card, volume 100%" "[[ '$SINK' == alsa_output* && '$VOL' == 'Volume: 1.00' ]]" "$SINK, $VOL"
r "security: SELinux enforces" "[ \"\$(getenforce)\" = Enforcing ]" "$(getenforce)"
AVC=$(sudo -n journalctl -b -o cat --no-pager | grep 'avc:  denied' | sed -E 's/.*(\{[^}]*\}).*comm=("[^"]*").*scontext=([^ ]*).*tcontext=([^ ]*).*tclass=(.*)/\1 \2 \3 \4 \5/' | sort | uniq -c)
r "security: SELinux had nothing to refuse" "[ -z \"\$AVC\" ]" "${AVC:-none}"
r "no lock, dim, blank or sleep, whatever the user's settings say" "[ \"\$(kreadconfig6 --file kscreenlockerrc --group Daemon --key Autolock)\" = false ] && [ \"\$(kreadconfig6 --file powerdevilrc --group AC --group Display --key TurnOffDisplayWhenIdle)\" = false ] && [ \"\$(kreadconfig6 --file powerdevilrc --group AC --group SuspendAndShutdown --key AutoSuspendAction)\" = 0 ]" "fixed in /etc/xdg"
busctl --user call org.freedesktop.ScreenSaver /ScreenSaver org.freedesktop.ScreenSaver Lock >/dev/null 2>&1; loginctl lock-sessions; sleep 2
r "no lock: even an app asking for it gets none" "! pgrep -f kscreenlocker_greet" "no kscreenlocker_greet"
r "secrets: KWallet off, passwordless keyring answers" "[ \"\$(kreadconfig6 --file kwalletrc --group Wallet --key Enabled)\" = false ] && timeout 10 busctl --user call org.freedesktop.secrets /org/freedesktop/secrets org.freedesktop.Secret.Service Unlock ao 1 /org/freedesktop/secrets/collection/login | grep -qF 'collection/login\" \"/\"'" "login keyring unlocks without a prompt"
r "trust: polkit allows admin actions" "pkcheck --action-id org.freedesktop.timedate1.set-timezone --process \$\$" "pkcheck yes"
NET=$(python3 -c 'from gi.repository import Gio; m=Gio.NetworkMonitor.get_default(); print(type(m).__name__, int(m.get_connectivity()))')
r "software: apps see the network as online" "grep -q ' 4$' <<<'$NET'" "$NET (4 = full), NetworkManager $(systemctl is-active NetworkManager)"
r "network: the Mac's names, and big packets out" "resolvectl dns | grep -q 192.168.127.1 && ip route show dev eth0 default | grep -q 'advmss 65480'" "$(ip route show dev eth0 default)"
r "software: Flathub, with the Mac's GPU for its apps" "flatpak remotes --user | grep -q flathub && ls ~/.local/share/flatpak/extension/org.freedesktop.Platform.GL.host/aarch64/*/lib/libvulkan_virtio.so" "$(flatpak config --user --get languages)"
BG=$(sed -n 's/^Image=//p' ~/.config/plasma-org.kde.plasma.desktop-appletsrc | sort -u)
r "wallpaper: Gnomac's" "[ \"\$BG\" = file:///usr/share/wallpapers/Gnomac/ ]" "$BG"
MT=$(for m in image/jpeg image/png image/webp application/pdf video/mp4 application/zip text/plain inode/directory; do printf '%s=%s ' $m "$(XDG_CURRENT_DESKTOP=KDE KDE_SESSION_VERSION=6 xdg-mime query default $m)"; done)
r "files: every common type has its own app, not the browser" "! grep -qE '= |chrome|firefox' <<<\"\$MT\"" "$MT"
S=$(sed -n 's/^file:\/\/\(.*\) Gnomac on the Mac$/\1/p' ~/.config/gtk-3.0/bookmarks)
r "files: the Mac's folder, in Dolphin's places too, can be written" "mountpoint -q '$S' && touch '$S/.e2e' && rm '$S/.e2e' && grep -qF 'file://$S\"' ~/.local/share/user-places.xbel" "$S"
r "clipboard: Gnomac's service runs, copy and paste inside Plasma" "systemctl --user is-active -q mac-clip && wl-copy gnomac-clip >/dev/null 2>&1 && [ \"\$(timeout 5 wl-paste -n)\" = gnomac-clip ]" "round trip"
r "closing: the engine finds gnomac-quit" "command -v gnomac-quit" "$(readlink /usr/local/bin/gnomac-quit)"
r "apps: a small one from Fedora, as Discover installs it" "sudo -n dnf remove -y -q sl; timeout 60 pkcon -y -p refresh; timeout 120 pkcon -y -p install sl; rpm -q sl" "sl through PackageKit as $(id -un), no sudo"
FAILED=$({ systemctl --failed --plain --no-legend; systemctl --user --failed --plain --no-legend; } | awk '{print $1}' | xargs)
r "no service has failed" "[ -z '$FAILED' ]" "${FAILED:-none}"
CR=$(sudo -n coredumpctl list --no-legend --since "$(uptime -s)" 2>/dev/null | awk '{print $NF, $0}' | cut -c1-150)
r "no program has crashed" "[ -z \"\$CR\" ]" "${CR:-none}"
echo "e2e-verify-kde: $FAILS check(s) failed"; exit $((FAILS > 0))
