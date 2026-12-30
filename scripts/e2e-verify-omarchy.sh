#!/bin/bash
# Is an Omarchy machine what setup promises? Its desktop must be open. Prints "PASS|FAIL <what>: <evidence>" lines.
#   scripts/e2e-verify-omarchy.sh <machine folder>     (runs itself in Linux, over ssh)
if [ $# = 1 ]; then
  F=$(cd "$(dirname "$0")" && pwd)/${0##*/}; cd "$1" || exit 1; exec ssh -q -F /dev/null -i key -p "$(cat port)" -o IdentityAgent=none -o StrictHostKeyChecking=yes -o UserKnownHostsFile=known_hosts t@127.0.0.1 bash -s <"$F"
fi
BUS=/run/user/$(id -u); export XDG_RUNTIME_DIR=$BUS DBUS_SESSION_BUS_ADDRESS=unix:path=$BUS/bus GIO_USE_VFS=local OMARCHY_PATH=/usr/share/omarchy PATH=/usr/share/omarchy/bin:$PATH
FAILS=0
r() { if eval "$2" >/dev/null 2>&1; then echo "PASS $1: $3"; else echo "FAIL $1: $3"; FAILS=$((FAILS + 1)); fi; }
WD=$(systemctl --user show-environment | sed -n 's/^WAYLAND_DISPLAY=//p'); export WAYLAND_DISPLAY=${WD:-none}
HYPRLAND_INSTANCE_SIGNATURE=$(systemctl --user show-environment | sed -n 's/^HYPRLAND_INSTANCE_SIGNATURE=//p'); export HYPRLAND_INSTANCE_SIGNATURE
H=$(pgrep -xu "$(id -u)" Hyprland | head -1); Q=$(pgrep -xu "$(id -u)" quickshell | head -1)

# --- a normal installation of Omarchy ---
r "Omarchy, its stable channel" "[ \"\$(omarchy-version-channel)\" = stable ]" "$(pacman -Q omarchy) $(uname -r)"
SIG=$(for x in $(pacman-conf --repo-list); do pacman-conf --repo "$x" SigLevel; done; pacman-conf SigLevel)
r "every package is signed" "grep -q '^PackageRequired' <<<'$SIG' && ! grep -qE 'Never|Optional.*Package|^PackageOptional|TrustAll' <<<'$SIG'" "$(sort -u <<<"$SIG" | xargs)"
r "Omarchy's own packages are untouched" "[ -z \"\$(sudo -n pacman -Qkkq omarchy omarchy-settings hyprland aquamarine quickshell mesa vulkan-virtio 2>/dev/null | grep -vE ' /etc/(nsswitch.conf|pam.d/omarchy-lock-password|pacman.conf|limine-entry-tool.d/omarchy-(defaults|uki).conf)$')\" ]" "$(sudo -n pacman -Qkkq omarchy omarchy-settings hyprland aquamarine quickshell mesa vulkan-virtio 2>/dev/null | xargs)"
r "the disk as Omarchy lays it out: btrfs, snapshots, its boot entries" "[ \"\$(findmnt -no FSTYPE,FSROOT / | xargs)\" = 'btrfs /@' ] && findmnt /home && findmnt /boot && sudo -n snapper -c root list && sudo -n omarchy-boot-partitions" "$(findmnt -no SOURCE,OPTIONS / | cut -c1-90)"
r "an enlarged disk is used" "[ \"\$(df --output=size -BG / | tail -1 | tr -dc 0-9)\" -gt 90 ]" "$(df -h --output=size / | tail -1 | xargs)"
r "nobody has a password" "[ \"\$(sudo -n passwd -S root | cut -d' ' -f2) \$(sudo -n passwd -S $(id -un) | cut -d' ' -f2)\" = 'L L' ]" "root and $(id -un) are locked"
r "firewall: on, the Mac may come in" "sudo -n ufw status | grep -q 'Status: active' && sudo -n ufw status | grep -q 192.168.127.1" "$(sudo -n ufw status | grep -c ALLOW) rules"

# --- the desktop on the Mac's window ---
r "session: Hyprland runs under desk, with Omarchy's shell" "systemctl is-active -q desk && [ -n '$H' ] && [ -n '$Q' ] && ! systemctl is-active -q greetd" "$(systemctl is-active desk) on $WD"
r "session: no error in Hyprland's settings" "[ -z \"\$(hyprctl configerrors | grep -v '^no errors' | tr -d '[:space:]')\" ]" "$(hyprctl configerrors | head -2 | xargs)"
GL=$(grep -hoE ' Renderer: .*' "$BUS/hypr/$HYPRLAND_INSTANCE_SIGNATURE/hyprland.log" | head -1)
r "screen: drawn by the Mac's GPU, the shell's too" "grep -q Venus <<<\"\$GL\" && grep -q renderD128 <(ls -l /proc/$Q/fd)" "$GL"
M=$(hyprctl monitors -j | jq -r '.[0] | "\(.width)x\(.height)@\(.refreshRate | round) scale \(.scale)"')
r "screen: the window's size, Retina scale 2" "[ \"\${M%%@*}\" = \"\$(cat /sys/class/drm/card*-Virtual-1/modes | head -1)\" ] && grep -q 'scale 2$' <<<'$M'" "$M"
# Omarchy has no vainfo: a second of video, decoded by the chip and by ffmpeg itself, must be the same pictures
chip() { # codec, encoder, file
  local f=/tmp/e2e-$3; ffmpeg -v error -y -f lavfi -i testsrc=s=640x360:r=30:d=1 -pix_fmt yuv420p -c:v "$2" "$f" || return
  echo "$1 $([ "$(tr '\0' '\n' <"/proc/$H/environ" | grep ^LIBVA | xargs -I{} env {} ffmpeg -v error -hwaccel vaapi -hwaccel_device /dev/dri/renderD128 -hwaccel_output_format vaapi -i "$f" -vf hwdownload,format=nv12 -f md5 -)" = "$(ffmpeg -v error -i "$f" -vf format=nv12 -f md5 -)" ] && echo same || echo wrong)"; rm "$f"
}
V=$({ chip VP9 libvpx-vp9 v.webm; chip H.264 libx264 v.mp4; } 2>&1 </dev/null | xargs)
r "video: the Mac's chip decodes VP9 and H.264" "[ '$V' = 'VP9 same H.264 same' ]" "$V"
SINK=$(timeout 5 pactl get-default-sink); VOL=$(timeout 5 wpctl get-volume @DEFAULT_AUDIO_SINK@)
r "sound: a real sound card, volume 100%" "[[ '$SINK' == alsa_output* && '$VOL' == 'Volume: 1.00' ]]" "$SINK, $VOL"
r "microphone: off when nobody records, Superwhisper or not" "grep -qx closed /proc/asound/card*/pcm*c/sub0/status" "$(head -1 /proc/asound/card*/pcm*c/sub0/status)"
LK=$(omarchy-shell lock lock 2>&1); sleep 1
r "no lock: it is refused, and there is no screensaver" "[ '$LK' = missing-pam ] && ! omarchy-hyprland-session-locked && [ -f ~/.local/state/omarchy/indicators/stay-awake ]" "$LK"
r "trust: polkit allows admin actions" "pkcheck --action-id org.freedesktop.timedate1.set-timezone --process \$\$" "pkcheck yes"
r "secrets: a keyring that asks for no password" "echo -n s3 | timeout 10 secret-tool store --label=e2e gnomac e2e && [ \"\$(timeout 10 secret-tool lookup gnomac e2e)\" = s3 ] && secret-tool clear gnomac e2e" "$(cat ~/.local/share/keyrings/default)"
NET=$(python3 -c 'from gi.repository import Gio; m=Gio.NetworkMonitor.get_default(); print(type(m).__name__, int(m.get_connectivity()))')
r "software: apps see the network as online" "grep -q ' 4$' <<<'$NET'" "$NET (4 = full), NetworkManager $(systemctl is-active NetworkManager)"
r "network: the Mac's names, and big packets out" "resolvectl dns | grep -q 192.168.127.1 && ! grep -q '^hosts:.*mdns' /etc/nsswitch.conf && ip route show dev eth0 default | grep -q 'advmss 65480'" "$(ip route show dev eth0 default)"
S=$(sed -n 's/^file:\/\/\(.*\) Gnomac on the Mac$/\1/p' ~/.config/gtk-3.0/bookmarks)
r "files: the Mac's folder, in the file manager too, can be written" "mountpoint -q '$S' && touch '$S/.e2e' && rm '$S/.e2e'" "$S"
MT=$(for m in image/jpeg image/png image/webp application/pdf video/mp4 text/plain inode/directory; do printf '%s=%s ' $m "$(xdg-mime query default $m)"; done)
r "files: every common type has its own app, not the browser" "! grep -qE '= |chrom|firefox' <<<\"\$MT\"" "$MT"
r "clipboard: Gnomac's service runs, copy and paste inside Omarchy" "systemctl --user is-active -q mac-clip && wl-copy gnomac-clip >/dev/null 2>&1 && [ \"\$(timeout 5 wl-paste -n)\" = gnomac-clip ]" "round trip"
r "closing: the engine finds gnomac-quit" "command -v gnomac-quit" "$(readlink /usr/local/bin/gnomac-quit)"
r "menu: Option-Space opens it, as Cmd-Space is the Mac's" "hyprctl binds -j | jq -e '[.[] | select(.modmask == 8 and (.key | ascii_downcase) == \"space\").description] == [\"Omarchy menu\"]'" "ALT + SPACE"
N=$(hyprctl clients -j | jq length); setsid foot -a e2e-foot >/dev/null 2>&1 & sleep 3; N2=$(hyprctl clients -j | jq length)
hyprctl -q dispatch 'hl.dsp.window.close({ window = "class:e2e-foot" })'; sleep 1; N3=$(hyprctl clients -j | jq length)
r "a terminal opens and closes" "[ '$N2' = $((N + 1)) ] && [ '$N3' = '$N' ]" "$N, $N2, $N3 windows"
r "apps: a small one, as Omarchy installs and removes it" "omarchy-pkg-add sl && pacman -Q sl && omarchy-pkg-drop sl && ! pacman -Q sl" "sl through omarchy-pkg-add, no password"
r "updates: Omarchy has nothing to migrate" "[ -z \"\$(omarchy-migrate --pending 2>/dev/null)\" ]" "omarchy-migrate"
FAILED=$({ systemctl --failed --plain --no-legend; systemctl --user --failed --plain --no-legend; } | awk '{print $1}' | xargs)
r "no service has failed" "[ -z '$FAILED' ]" "${FAILED:-none}"
CR=$(sudo -n coredumpctl list --no-legend --since "$(uptime -s)" 2>/dev/null | awk '{print $NF, $0}' | cut -c1-150)
r "no program has crashed" "[ -z \"\$CR\" ]" "${CR:-none}"
echo "e2e-verify-omarchy: $FAILS check(s) failed"; exit $((FAILS > 0))
