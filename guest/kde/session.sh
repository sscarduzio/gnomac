#!/bin/bash
# KDE Plasma session shown on the Mac as one window: KWin runs nested on OrbStack's Wayland display (wayland-0),
# like a Linux app. Started by gnomac-session.service (this machine's KDE variant, installed by the kdesession step).
# Plasma 6 runs as systemd user units on the user bus (plasma-kwin_wayland, plasmashell, ksmserver...):
# startplasma-wayland hands this environment to them and returns when the session ends.
unset DISPLAY ORB_FIX_UINT8_DISABLE
export XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=KDE KDE_FULL_SESSION=true
# GLib >= 2.90 asks systemd-resolved (not running in OrbStack machines) and reports "local only"
export GIO_USE_NETWORK_MONITOR=netlink
# A logind session for Plasma's session management (it has none of its own as a user service): the user's
# systemd manager session (linger), as GNOME's launcher does.
[ -n "$XDG_SESSION_ID" ] || XDG_SESSION_ID=$(loginctl list-sessions --no-legend | awk -v u="$(id -u)" '$2==u{print $1; exit}')
export XDG_SESSION_ID
# OrbStack's GPU drops 8-bit index draws (orbstack/orbstack#2851): without the uint8 layer KWin draws no text.
if [ ! -f "/etc/vulkan/implicit_layer.d/orb_uint8_layer.json" ]; then
  echo "gnomac: orb-uint8-layer not installed, using software GL" >&2
  export LIBGL_ALWAYS_SOFTWARE=1
fi
# Plasma's desktop portal needs the bus name OrbStack's helper holds; wait until that is settled (portal-name.py)
exec 3< <(exec python3 /opt/gnomac/kde/portal-name.py)
read -r -t 15 _ <&3 || true
exec 3<&-
python3 /opt/gnomac/chrome-camera.py
exec startplasma-wayland
