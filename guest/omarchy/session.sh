#!/bin/bash
# Omarchy shown on the Mac as one window: Hyprland runs nested on OrbStack's Wayland display (wayland-0), like a Linux app. Started by
# gnomac-session.service. Everything from here on is Omarchy's own session, as its login screen starts it (omarchy-hyprland.service, with
# hyprland.conf); this waits for its end.
[ ! -f /opt/gnomac/chrome-camera.py ] || python3 /opt/gnomac/chrome-camera.py
# Omarchy's desktop portal needs the bus name OrbStack's helper holds; wait until that is settled (portal-name.py)
exec 3< <(exec python3 /opt/gnomac/portal-name.py)
read -r -t 15 _ <&3 || true
exec 3<&-
# Hyprland gets the Mac's display from hyprland.conf. Not from here: Omarchy takes the first WAYLAND_DISPLAY it sees for Hyprland's own.
unset WAYLAND_DISPLAY DISPLAY XAUTHORITY SDL_VIDEODRIVER HYPRLAND_INSTANCE_SIGNATURE ORB_FIX_UINT8_DISABLE
systemctl --user unset-environment WAYLAND_DISPLAY DISPLAY HYPRLAND_INSTANCE_SIGNATURE
# Set at setup: the user manager may have started before that
set -a; . /etc/locale.conf; set +a
# GLib >= 2.90 asks systemd-resolved (not running in OrbStack machines) and reports "local only"
export GIO_USE_NETWORK_MONITOR=netlink
# OrbStack's GPU drops 8-bit index draws (orbstack/orbstack#2851)
if [ ! -f /etc/vulkan/implicit_layer.d/orb_uint8_layer.json ]; then
  echo "gnomac: orb-uint8-layer not installed, using software GL" >&2
  export LIBGL_ALWAYS_SOFTWARE=1
fi
exec /usr/share/omarchy/bin/omarchy-system-session start
