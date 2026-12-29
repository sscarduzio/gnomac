# (in Linux, once) GNOME beside KDE on the machine's screen, started by desk.service as user t. No login screen, no lock.
set -e
sudo dnf install -yq --setopt=install_weak_deps=False gnome-shell mutter gnome-session-wayland-session gnome-settings-daemon gnome-control-center nautilus ptyxis gnome-text-editor gnome-backgrounds \
    gnome-keyring xdg-desktop-portal-gnome xdg-user-dirs adwaita-sans-fonts adwaita-icon-theme google-noto-sans-fonts google-noto-emoji-fonts dconf python3-gobject >/tmp/dnf.log 2>&1 || { tail -20 /tmp/dnf.log; exit 1; }
sudo systemctl disable gdm 2>/dev/null || true
# same defaults as the released Gnomac (guest/dconf), without the entries for its stand-in session manager
sudo mkdir -p /etc/dconf/db/local.d/locks /etc/dconf/profile; [ -e /etc/dconf/profile/user ] || printf 'user-db:user\nsystem-db:local\n' | sudo tee /etc/dconf/profile/user >/dev/null
sudo tee /etc/dconf/db/local.d/00-gnomac >/dev/null <<'X'
[org/gnome/desktop/screensaver]
lock-enabled=false
idle-activation-enabled=false
[org/gnome/desktop/lockdown]
disable-lock-screen=true
disable-user-switching=true
[org/gnome/desktop/session]
idle-delay=uint32 0
[org/gnome/settings-daemon/plugins/power]
idle-dim=false
sleep-inactive-ac-type='nothing'
sleep-inactive-battery-type='nothing'
[org/gnome/shell]
welcome-dialog-last-shown-version='999'
enabled-extensions=['gnomac-open@gnomac']
X
printf '/org/gnome/desktop/screensaver/lock-enabled\n/org/gnome/desktop/screensaver/idle-activation-enabled\n/org/gnome/desktop/lockdown/disable-lock-screen\n/org/gnome/desktop/session/idle-delay\n' | sudo tee /etc/dconf/db/local.d/locks/gnomac >/dev/null
sudo dconf update; mkdir -p ~/.local/share/gnome-shell; touch ~/.local/share/gnome-shell/lock-warning-shown
# in place of KDE; `sudo rm` of this file brings KDE back
sudo mkdir -p /etc/systemd/system/desk.service.d; sudo tee /etc/systemd/system/desk.service.d/gnome.conf >/dev/null <<'X'
[Service]
Environment=XDG_CURRENT_DESKTOP=GNOME XDG_SESSION_DESKTOP=gnome
ExecStart=
ExecStart=/usr/bin/gnome-session --session=gnome --no-reexec
X
sudo systemctl daemon-reload; rpm -q gnome-shell mutter gnome-session mesa-vulkan-drivers; getcap /usr/bin/gnome-shell; sync
