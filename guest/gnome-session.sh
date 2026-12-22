#!/bin/bash
# Full GNOME Shell session, shown on the Mac as one window by OrbStack's Linux Apps host. Started by the systemd
# user unit gnomac-session.service (installed by the app's provisioning, /opt/gnomac = this folder).
# SHELL_GPU=0 forces software GL for the Shell; MDK_FIX=0 uses the stock mutter-devkit viewer.
unset DISPLAY ORB_FIX_UINT8_DISABLE
export XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=GNOME
# GLib >= 2.90 (Fedora 45) asks systemd-resolved, which OrbStack machines don't run, and reports "local only", so
# GNOME Software queues installs. The netlink monitor (GLib's default before) sees OrbStack's route.
export GIO_USE_NETWORK_MONITOR=netlink
# The Shell's Power Off / Restart dialog needs a logind session; started as a user service, GNOME has none of its
# own, so borrow the user's systemd manager session (linger).
[ -n "$XDG_SESSION_ID" ] || XDG_SESSION_ID=$(loginctl list-sessions --no-legend | awk -v u="$(id -u)" '$2==u{print $1; exit}')
export XDG_SESSION_ID
# Read by the patched viewer (0002 patch): the Mac app finds this machine's window by title.
MDK_WINDOW_TITLE="GNOME — $(hostname -s)"; export MDK_WINDOW_TITLE
# The stock viewer makes the virtual monitor 0 Hz, so GTK >= 4.24 apps get refresh = 4.29 s and lag by seconds.
# Mutter hard-codes /usr/libexec/mutter-devkit, so run in a private mount namespace with the patched viewer
# bind-mounted over it (the package is not modified). A mutter update falls back to stock until re-provisioned.
SELF=$(readlink -f "$0"); FIX=$(dirname "$SELF")/mdk
if [ -z "$MDK_FIX_NS" ] && [ "${MDK_FIX:-1}" = 1 ] && [ -x "$FIX/mutter-devkit" ]; then
  if [ "$(cat "$FIX/mutter-devkit.version" 2>/dev/null)" = "$(rpm -q --qf '%{VERSION}-%{RELEASE}' mutter-devkit)" ]; then
    exec sudo -n --preserve-env unshare -m --propagation slave sh -c \
      'mount --bind "$0/mutter-devkit" /usr/libexec/mutter-devkit &&
       exec setpriv --reuid="$1" --regid="$2" --init-groups env MDK_FIX_NS=1 HOME="$3" PATH="$4" "$5"' \
      "$FIX" "$(id -u)" "$(id -g)" "$HOME" "$PATH" "$SELF"
  fi
  echo "gnomac: patched mutter-devkit is for another mutter version; using the stock viewer (run setup again)" >&2
fi
# OrbStack's GPU drops 8-bit index draws (orbstack/orbstack#2851): without the uint8 layer the Shell draws no text.
# In the home folder until 0.2.0: Update System brings this file before setup has moved the layer.
if [ ! -f /etc/vulkan/implicit_layer.d/orb_uint8_layer.json ] && [ ! -f ~/.local/share/vulkan/implicit_layer.d/orb_uint8_layer.json ] &&
  [ "${SHELL_GPU:-1}" = 1 ]; then
  echo "gnomac: orb-uint8-layer not installed, using software GL for the Shell" >&2
  SHELL_GPU=0
fi
# Software GL is set on gnome-shell only; the gnomac@gnomac extension unsets it once the Shell's GL is up.
SW=; [ "${SHELL_GPU:-1}" = 1 ] || SW=LIBGL_ALWAYS_SOFTWARE=1
python3 "$(dirname "$SELF")/chrome-camera.py"
exec dbus-run-session -- bash -c '
  # until it answers, 3 s at most (by asking: a killed one leaves its socket file behind)
  up() { local end=$((SECONDS + 3)); until timeout 1 "$@" >/dev/null 2>&1 || [ $SECONDS -ge $end ]; do sleep .02; done; }
  pipewire & up pw-cli info 0; wireplumber & pipewire-pulse 2>/dev/null &
  # Power Off / Restart / Log Out (no gnome-session in --devkit mode)
  /usr/bin/python3 "$2"/session-manager.py &
  # D-Bus-activated apps (Camera, Files, ...) get this env, not the Shell'"'"'s: without it they open on OrbStack'"'"'s
  # display (wayland-0) instead of GNOME, i.e. no window. gnome-session would do this; --devkit has none.
  dbus-update-activation-environment WAYLAND_DISPLAY=gnome-wl XDG_SESSION_TYPE XDG_CURRENT_DESKTOP
  up pactl info; gdbus wait --session --timeout 3 org.gnome.SessionManager  # what the Shell looks for as it starts
  exec env $1 gnome-shell --devkit --wayland --no-x11 --wayland-display=gnome-wl
' _ "$SW" "$(dirname "$SELF")"
