# (in Linux, once) KDE Plasma on the machine's screen, started by systemd as user t
set -e
# sound: the cloud kernel comes without it
sudo dnf install -yq kernel-modules-$(uname -r) pipewire-pulseaudio wl-clipboard
# PipeWire goes in steps of 21 ms, also when a program asks for shorter ones, as calls and games do: those came too late now and then, a hole each.
# The microphone's own pace leads, and it is off 1 s after the last program, not 5
sudo mkdir -p /etc/wireplumber/wireplumber.conf.d; sudo tee /etc/wireplumber/wireplumber.conf.d/51-gnomac.conf >/dev/null <<X
monitor.alsa.rules = [
  { matches = [ { node.name = "~alsa_.*virtio_mmio.*" } ], actions = { update-props = { node.force-quantum = 1024 } } }
  { matches = [ { node.name = "~alsa_input.*virtio_mmio.*" } ], actions = { update-props = { api.alsa.disable-tsched = true, api.alsa.period-size = 1024, session.suspend-timeout-seconds = 1 } } }
]
X
# mesa-vulkan-drivers: without it everything still starts, but is drawn in software. The last line is for the tests
sudo dnf install -yq --setopt=install_weak_deps=False plasma-desktop plasma-workspace plasma-workspace-wallpapers kwin-wayland konsole dolphin kwrite plasma-breeze breeze-icon-theme breeze-cursor-theme xorg-x11-server-Xwayland \
    mesa-vulkan-drivers mesa-dri-drivers mesa-libEGL mesa-libGL vulkan-loader ffmpeg-free firefox google-noto-sans-vf-fonts dejavu-sans-mono-fonts pipewire wireplumber kscreen kde-cli-tools \
    pulseaudio-utils egl-utils libva-utils vulkan-tools >/tmp/dnf.log 2>&1 || { tail -20 /tmp/dnf.log; exit 1; }
# the versions are claimed: only transform feedback is missing (KosmicKrisp has none), and without them Firefox paints in software
echo 'pref("gfx.webrender.all", true);' | sudo tee /usr/lib64/firefox/defaults/pref/gnomac.js >/dev/null
printf '%s\n' 'VK_LOADER_DRIVERS_SELECT=*virtio*' MESA_LOADER_DRIVER_OVERRIDE=zink MESA_GL_VERSION_OVERRIDE=3.3 MESA_GLES_VERSION_OVERRIDE=3.2 | sudo tee /etc/environment >/dev/null
# the Mac locks and blanks its screen itself, and nobody here has a password for Plasma's lock screen. [$i]: fixed
printf '%s\n' '[Daemon][$i]' Autolock=false LockOnResume=false Timeout=0 | sudo tee /etc/xdg/kscreenlockerrc >/dev/null
printf '%s\n' '[AC][Display][$i]' DimDisplayWhenIdle=false TurnOffDisplayWhenIdle=false LockBeforeTurnOffDisplay=false '[AC][SuspendAndShutdown][$i]' AutoSuspendAction=0 | sudo tee /etc/xdg/powerdevilrc >/dev/null
sudo tee /etc/systemd/system/desk.service >/dev/null <<X
[Unit]
# After: a desktop started while the text console is still letting go of the terminal ends at once
After=systemd-user-sessions.service getty@tty1.service kmsconvt@tty1.service
Conflicts=getty@tty1.service kmsconvt@tty1.service
# a desktop that failed a few times in a row is tried again, for ever: there is nothing else on the screen
StartLimitIntervalSec=0
[Service]
User=t
PAMName=login
TTYPath=/dev/tty1
StandardInput=tty
StandardOutput=journal
Environment=XDG_SESSION_TYPE=wayland XDG_SESSION_CLASS=user XDG_CURRENT_DESKTOP=KDE
# KDE's clipboard history puts the last session's copy back over the Mac's as it starts, or, told not to keep it, empties the clipboard: let it find none
ExecStartPre=-/usr/bin/rm -rf /home/t/.local/share/klipper
# KWin and the panel are the user manager's: one left by a crash or a restart of this unit has lost the screen, and would stay
ExecStartPre=-/usr/bin/systemctl --user stop graphical-session.target
ExecStart=/usr/bin/startplasma-wayland
# after Log Out there would be nothing to log in with
Restart=always
RestartSec=1
X
sudo systemctl daemon-reload; sudo gpasswd -a t video >/dev/null; rpm -q kwin plasma-desktop firefox; df -h / | tail -1
# KDE's splash helper (plasma_waitforname) ignores the request to stop, and shutting down waited 45 s for it
sudo mkdir -p /etc/systemd/user.conf.d; printf '[Manager]\nDefaultTimeoutStopSec=3s\n' | sudo tee /etc/systemd/user.conf.d/gnomac.conf >/dev/null
# plasmashell sometimes locks itself up while it closes (KGuiAddons' clipboard), its layout long saved: then it is ended without a core dump
sudo mkdir -p /etc/systemd/user/plasma-.service.d; printf '[Service]\nTimeoutStopSec=2\nTimeoutStopFailureMode=kill\n' | sudo tee /etc/systemd/user/plasma-.service.d/gnomac.conf >/dev/null
# the Mac window has a splash of its own
mkdir -p ~/.config; printf '[KSplash]\nEngine=none\nTheme=None\n' > ~/.config/ksplashrc
# Linux keeps file cache until it runs short, so the Mac would never see that memory again. Once a minute, when idle (load under 1) and above 1 GB, the 256 MB unused for longest go
sudo tee /etc/systemd/system/cache-back.service >/dev/null <<'X'
[Service]
Type=oneshot
ExecStart=/bin/sh -c 'read l x </proc/loadavg; [ $${l%%.*} = 0 ] || exit 0; while read k v u; do [ $$k = Cached: ] && [ $$v -gt 1000000 ] && echo 256M swappiness=0 >/sys/fs/cgroup/memory.reclaim; done </proc/meminfo; true'
X
sudo tee /etc/systemd/system/cache-back.timer >/dev/null <<'X'
[Timer]
OnBootSec=2min
OnUnitActiveSec=1min
AccuracySec=10s
[Install]
WantedBy=timers.target
X
sudo systemctl daemon-reload; sudo systemctl enable -q --now cache-back.timer
