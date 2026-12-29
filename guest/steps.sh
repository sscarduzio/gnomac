# shellcheck shell=bash
# Provisioning steps, run inside the machine as its default user (passwordless sudo) by the Mac app:
#   <vars> + this file + `<check|apply>_<step>`   piped to `bash -s` over ssh.
# check_* must be cheap and side-effect free (exit 0 = done); apply_* must be safe to rerun.
# The app records "<step> <version>" in ~/.local/state/gnomac/steps after apply+check pass.
set -euo pipefail
trap 'echo "steps.sh: failed at line $LINENO: $BASH_COMMAND" >&2' ERR
D=/opt/gnomac
# gsettings under dbus-run-session would activate gvfs, whose FUSE daemon keeps our output open (hang)
export GIO_USE_VFS=local
DESKTOP_PKGS="gnome-shell mutter-devkit gnome-control-center nautilus gnome-software gnome-text-editor ptyxis gnome-backgrounds xdg-user-dirs
  xdg-desktop-portal-gnome adwaita-sans-fonts google-noto-sans-fonts google-noto-emoji-fonts
  pipewire wireplumber pipewire-pulseaudio pipewire-utils pipewire-gstreamer pulseaudio-utils
  gstreamer1-plugins-good gstreamer1-plugins-bad-free python3-gobject flatpak snapshot dbus-daemon gnome-keyring
  gnome-settings-daemon wl-clipboard"
# KDE Plasma machines (gnomac setup --desktop kde): Plasma 6, the tools Gnomac drives it with (kwriteconfig6,
# qdbus), viewers for images, PDFs, video and archives (without them the browser opens everything), and what hold.cpp builds with.
KDE_PKGS="plasma-workspace plasma-desktop kwin konsole dolphin plasma-systemsettings plasma-discover plasma-discover-flatpak
  gwenview okular haruna ark kcalc kf6-kimageformats kdegraphics-thumbnailers ffmpegthumbs kio-extras kde-cli-tools xdg-utils
  kate breeze-icon-theme xdg-desktop-portal-kde kf6-kconfig qt6-qttools wayland-utils spectacle xdg-user-dirs
  google-noto-sans-fonts google-noto-sans-mono-fonts google-noto-emoji-fonts
  pipewire wireplumber pipewire-pulseaudio pipewire-utils pipewire-gstreamer pulseaudio-utils
  gstreamer1-plugins-good gstreamer1-plugins-bad-free python3-gobject flatpak dbus-daemon gnome-keyring wl-clipboard
  xorg-x11-server-Xwayland gcc-c++ qt6-qtbase-devel"
# Every language, as on macOS (some 160 MB): Fedora's own fonts for today's languages, the Noto fonts for the other
# scripts, and two fonts of last resort for characters none of those has (99-gnomac-fonts.conf keeps them off
# everything else). Not google-noto-fonts-all: 600 MB, with every serif and older copies.
FONT_PKGS="fontconfig default-fonts-cjk-sans default-fonts-other-sans hanamin-fonts unifont-ttf-fonts"
NOTO_SANS="adlam-vf avestan balinese-vf bamum-vf bassa-vah-vf batak bhaiksuki brahmi buginese buhid carian
  caucasian-albanian chakma cham-vf coptic cuneiform cypriot deseret duployan egyptian-hieroglyphs elbasan
  glagolitic grantha gunjala-gondi-vf hanifi-rohingya-vf hanunoo hatran imperial-aramaic inscriptional-pahlavi
  inscriptional-parthian javanese-vf kaithi kayah-li-vf kharoshthi khudawadi lepcha limbu linear-a linear-b
  lisu-vf lycian lydian mahajani malayalam-vf mandaic manichaean marchen masaram-gondi math mende-kikakui
  meroitic miao modi mongolian mro multani nabataean nag-mundari-vf new-tai-lue-vf newa ogham old-hungarian
  old-italic old-north-arabian old-permic old-persian old-south-arabian old-turkic osage osmanya pahawh-hmong
  palmyrene pau-cin-hau phagspa phoenician psalter-pahlavi rejang runic samaritan saurashtra sharada shavian
  siddham sora-sompeng-vf sundanese-vf sunuwar syloti-nagri symbols-2 symbols-vf tagalog tagbanwa tai-le
  tai-tham-vf tai-viet takri tamil-supplement tifinagh tirhuta ugaritic vai wancho warang-citi"
NOTO_OTHER="music naskh-arabic-vf serif-ahom serif-khojki-vf serif-np-hmong-vf serif-tibetan-vf serif-yezidi-vf"
noto_pkgs() { printf 'google-noto-sans-%s-fonts ' $NOTO_SANS; printf 'google-noto-%s-fonts ' $NOTO_OTHER; }
BUILD_PKGS="gcc patch cpio dnf5-plugins vulkan-headers vulkan-loader-devel glib2-devel gtk4-devel libadwaita-devel
  pipewire-devel libdrm-devel libei-devel libxkbcommon-devel libepoxy-devel wayland-devel wayland-protocols-devel"
gs() { dbus-run-session gsettings "$@"; }
same() { [ -f "$2" ] && cmp -s "$1" "$2"; }
# The user's systemd manager comes up a few seconds after a fresh machine boots
userbus() { for _ in $(seq 60); do systemctl --user show-environment >/dev/null 2>&1 && return; sleep 1; done; }

# Some packages come from a single host (openh264): one refused download, or a moment
# without network, must not end a whole setup
retry() { for i in 1 2 3; do "$@" && return; sleep $((i * 5)); done; return 1; }
# Of what dnf says, only how far it is (the app shows it) and what went wrong. Half for the download, half for the installation
dnf_install() {
  retry sudo -n dnf install -y "$@" | awk '/^Running transaction/ {half = 50} /^\[ *[0-9]+\/[0-9]+\]/ {
    split(substr($0, 2), n, /[\/\]]/); p = int((half + 50 * n[1] / n[2]) / 5) * 5; if (p > was) {print "GNOMAC_PROGRESS " (was = p); fflush()} }'
}

check_desktop() { rpm -q $DESKTOP_PKGS >/dev/null; }
apply_desktop() { dnf_install $DESKTOP_PKGS; }

FONTCONF=/etc/fonts/conf.d/99-gnomac-fonts.conf
check_fonts() { rpm -q $FONT_PKGS >/dev/null && cmp -s $D/99-gnomac-fonts.conf $FONTCONF; }
apply_fonts() {
  sudo -n install -D -m 644 $D/99-gnomac-fonts.conf $FONTCONF
  dnf_install $FONT_PKGS
  # one that Fedora renamed leaves out its script, it must not end a setup (the nightly canary notices)
  # shellcheck disable=SC2046
  dnf_install --skip-unavailable $(noto_pkgs)
  # fontconfig keeps what it read from a font, whatever the rules say since: read them again
  sudo -n fc-cache -f; fc-cache -f
}

check_buildtools() { rpm -q $BUILD_PKGS >/dev/null; }
apply_buildtools() { dnf_install $BUILD_PKGS; }

# assets: written by the app itself (it knows the hash); nothing to do here

# What a desktop needs of the machine itself. Fedora's cloud image has no drivers for sound (kernel-modules, which dnf then keeps in step
# with the kernel) and none for the GPU. OpenGL is Mesa's zink on the Mac's Vulkan. The versions are claimed: only transform
# feedback is missing, and without them Firefox paints in software.
GPU_PKGS="mesa-vulkan-drivers mesa-dri-drivers mesa-libEGL mesa-libGL vulkan-loader"
GPU_ENV="VK_LOADER_DRIVERS_SELECT=*virtio* MESA_LOADER_DRIVER_OVERRIDE=zink MESA_GL_VERSION_OVERRIDE=3.3 MESA_GLES_VERSION_OVERRIDE=3.2"
check_machine() {
  local l; rpm -q $GPU_PKGS "kernel-modules-$(uname -r)" >/dev/null || return 1
  set -f; for l in $GPU_ENV; do grep -qxF "$l" /etc/environment || return 1; done; set +f
  for l in service timer; do same $D/units/cache-back.$l /etc/systemd/system/cache-back.$l || return 1; done; systemctl is-enabled -q cache-back.timer
}
apply_machine() {
  local l; dnf_install $GPU_PKGS "kernel-modules-$(uname -r)"
  sudo -n udevadm trigger --action=add --subsystem-match=virtio; sudo -n udevadm settle  # the sound card, without a restart
  set -f; for l in $GPU_ENV; do sudo -n sed -i "/^${l%%=*}=/d" /etc/environment; echo "$l" | sudo -n tee -a /etc/environment >/dev/null; done; set +f
  sudo -n install -m 644 $D/units/cache-back.{service,timer} /etc/systemd/system/; sudo -n systemctl daemon-reload; sudo -n systemctl enable -q --now cache-back.timer
}

# Linux's side of the network
# To Linux the whole Mac is one address. Its ssh server would lock that out for 15 s and more after four wrong keys, from whatever program, and Gnomac with it
SSHD=/etc/ssh/sshd_config.d/10-gnomac.conf
check_network() { [ -x /etc/NetworkManager/dispatcher.d/50-gnomac ] && sudo -n test -s $SSHD; }
apply_network() {
  sudo -n bash $D/net.sh
  echo 'PerSourcePenaltyExemptList 192.168.127.1' | sudo -n tee $SSHD >/dev/null && sudo -n systemctl reload sshd
}

# The Mac's video chip, for Firefox and everything else that asks VA-API: a driver where libva looks before Mesa's own. libva takes drivers
# made for an older one; if it ever doesn't, or finds the engine without this, programs decode by themselves.
VIDEO=/usr/lib64/dri-freeworld/virtio_gpu_drv_video.so
FFPREF=/usr/lib64/firefox/defaults/pref/gnomac.js
check_video() { [ -s $VIDEO ] && [ -s $FFPREF ] && rpm -q firefox ffmpeg-free libva-utils >/dev/null; }
apply_video() {
  dnf_install firefox ffmpeg-free libva-utils gcc libva-devel libdrm-devel
  local t; t=$(mktemp -d)
  cc -O2 -Wall -Wno-unused-parameter -fPIC -shared -fvisibility=hidden -o "$t/v.so" $D/gnomac_drv_video.c
  sudo -n install -D -m 755 "$t/v.so" $VIDEO; rm -r "$t"
  echo 'pref("gfx.webrender.all", true);' | sudo -n tee $FFPREF >/dev/null  # paint on the GPU, which Firefox does not know
}

# The Mac's camera, as a USB webcam: every program knows those. Firefox would ask for it through the desktop, which keeps a "no" for ever,
# also when its question was only closed: this way it asks by itself, for each site
CAMERA=/etc/systemd/system/mac-camera.service
CAMPREF=/usr/lib64/firefox/browser/defaults/preferences/00-gnomac.js
check_camera() { rpm -q "kernel-modules-extra-$(uname -r)" >/dev/null && same $D/camera.service $CAMERA && systemctl is-enabled -q mac-camera && [ -s $CAMPREF ]; }
apply_camera() {
  dnf_install "kernel-modules-extra-$(uname -r)"
  echo 'pref("media.webrtc.camera.allow-pipewire", false);' | sudo -n tee $CAMPREF >/dev/null
  sudo -n install -m 644 $D/camera.service $CAMERA; sudo -n systemctl daemon-reload
  sudo -n systemctl enable -q mac-camera; sudo -n systemctl restart mac-camera || echo "no camera from the Mac now: Linux tries again at its next start"
}

check_viewer() {
  [ -x $D/mdk/mutter-devkit ] && [ "$(cat $D/mdk/mutter-devkit.version)" = "$(rpm -q --qf '%{VERSION}-%{RELEASE}' mutter-devkit)" ]
}
apply_viewer() { sudo -n bash $D/mdk/build.sh; }

# The Mac's camera and microphone as PipeWire devices
check_media() { [ -x $D/mac-media ] && [ $D/mac-media -nt $D/mac-media.c ]; }
apply_media() {
  # shellcheck disable=SC2046
  sudo -n cc -O2 -Wall $D/mac-media.c -o $D/mac-media.new $(pkg-config --cflags --libs libpipewire-0.3 glib-2.0) -lm
  sudo -n mv $D/mac-media.new $D/mac-media
  userbus; for u in mac-camera mac-mic; do ! systemctl --user is-active -q $u || systemctl --user restart $u; done
}

# Trust the Mac user (the Mac is the security boundary): no polkit prompts, and a login keyring with an empty
# password so Chrome and other apps never ask for a keyring password (the user has no Linux password).
KR=~/.local/share/keyrings/login.keyring
check_trust() {
  sudo -n cmp -s $D/49-gnomac.rules /etc/polkit-1/rules.d/49-gnomac.rules && [ -f $KR ] &&
    [ "$(cat ~/.local/share/keyrings/default 2>/dev/null)" = login ]
}
apply_trust() {
  sudo -n install -m 644 $D/49-gnomac.rules /etc/polkit-1/rules.d/
  sudo -n systemctl try-restart polkit
  mkdir -p ~/.local/share/keyrings
  # gnome-keyring's textual format = an unencrypted keyring: always unlocked, never asks for a password.
  [ -f $KR ] || printf '[keyring]\ndisplay-name=Login\nctime=0\nmtime=0\nlock-on-idle=false\nlock-after=false\n' > $KR
  chmod 600 $KR
  echo login > ~/.local/share/keyrings/default
}

# Fedora's image comes with a list of where IP addresses are, 145 MB that only `ipcalc --geo-info` reads
check_spare() { [ -z "$(rpm -qa 'dbip-lite-*')" ]; }
apply_spare() { sudo -n dnf remove -y -q --no-autoremove 'dbip-lite-*'; }

# Flathub's aarch64 GL runtime has no Venus driver: copy the machine's own into a GL.host extension.
# A Mesa update (dnf upgrade) makes the check fail, so running setup again refreshes it.
FP_BRANCHES="25.08 26.08"
# The first session bus starts before flatpak is there and never looks at its services, so Plasma could not start such
# apps (Telegram: "The name is not activatable") until the machine restarted. It always reads /usr/local/share.
FP_BUS=/usr/local/share/dbus-1/services
FP_BUS_APPS=~/.local/share/flatpak/exports/share/dbus-1/services
# Without a choice Flatpak brings every language of an app's platform: 833 MB on disk with Telegram. The Mac's languages and English will do
fp_languages() {
  local l have; have=$(flatpak config --user --get languages 2>/dev/null)
  [ "$have" != '*' ] || return 0  # the user's: all of them
  for l in $GNOMAC_LANGUAGES; do [[ ";$have;" == *";$l;"* ]] || return 1; done
}
# A platform that came with all of them keeps them when it is updated: it is taken away and fetched again. Only what can be fetched; should that
# fail halfway, apps speak English until the next `flatpak update`, which brings it back. (By its platform: asked for by name, all languages come.)
fp_fewer_languages() {
  local ref
  for ref in $(flatpak list --user --runtime --all --columns=ref,options | awk '$1 ~ /\.Platform\.Locale\// && $2 !~ /partial/ {print $1}'); do
    timeout 60 flatpak remote-info --user flathub "$ref" >/dev/null 2>&1 || continue
    flatpak uninstall --user -y --noninteractive --force-remove "$ref" && retry flatpak update --user -y --noninteractive "${ref/.Locale/}" || return 0
  done
}
check_flatpak() {
  [ -d $FP_BUS ] && fp_languages || return 1
  grep -qx flathub <<<"$(flatpak remotes --user --columns=name)" || return 1
  for b in $FP_BRANCHES; do
    cmp -s /usr/lib64/libvulkan_virtio.so ~/.local/share/flatpak/extension/org.freedesktop.Platform.GL.host/aarch64/$b/lib/libvulkan_virtio.so || return 1
  done
}
apply_flatpak() {
  # not asked for again when it is there: --if-not-exists downloads the file all the same
  grep -qx flathub <<<"$(flatpak remotes --user --columns=name)" || retry flatpak remote-add --user flathub https://dl.flathub.org/repo/flathub.flatpakrepo
  BRANCHES="$FP_BRANCHES" bash $D/flatpak-venus.sh
  fp_languages || flatpak config --user --set languages "${GNOMAC_LANGUAGES// /;}"
  [ "$(flatpak config --user --get languages)" = '*' ] || fp_fewer_languages
  mkdir -p $FP_BUS_APPS
  [ -d $FP_BUS ] || { sudo -n mkdir -p ${FP_BUS%/*} && sudo -n ln -sfn $FP_BUS_APPS $FP_BUS; }
  busctl --user call org.freedesktop.DBus / org.freedesktop.DBus ReloadConfig
}

EXT=gnomac@gnomac
APPS=~/.local/share/applications
check_gnome() {
  [ "$(readlink ~/.local/share/gnome-shell/extensions/$EXT)" = $D/gnome-ext/$EXT ] &&
  cmp -s $D/gnomac-settings.desktop $APPS/gnomac-settings.desktop &&
  [ -f ~/.local/share/gnome-shell/lock-warning-shown ] &&
  ! systemctl is-enabled -q gdm 2>/dev/null &&
  [ "$(gs get org.gnome.mutter overlay-key)" = "'Alt_L'" ] &&
  grep -q "'$EXT'" <<<"$(gs get org.gnome.shell enabled-extensions)" &&
  sudo -n cmp -s $D/dconf/00-gnomac /etc/dconf/db/local.d/00-gnomac &&
  sudo -n cmp -s $D/dconf/00-gnomac.locks /etc/dconf/db/local.d/locks/00-gnomac &&
  grep -qx system-db:local /etc/dconf/profile/user &&
  [ "$(gs get org.gnome.desktop.screensaver lock-enabled)" = false ] &&
  [ "$(gs get org.gnome.desktop.session idle-delay)" = "uint32 0" ] &&
  [ "$(gs get org.gnome.settings-daemon.plugins.power idle-dim)" = false ] &&
  [ "$(gs writable org.gnome.desktop.screensaver lock-enabled)" = false ]
}
apply_gnome() {
  mkdir -p ~/.local/share/gnome-shell/extensions
  rm -f ~/.local/share/gnome-shell/extensions/libgl-unleak@gnomac  # merged into gnomac@gnomac
  ln -sfn $D/gnome-ext/$EXT ~/.local/share/gnome-shell/extensions/$EXT
  install -D -m 644 $D/gnomac-settings.desktop $APPS/gnomac-settings.desktop
  # gdm comes with gnome-shell but GNOME runs as gnomac-session, not through a display manager. While gdm runs, the
  # Shell sets up its lock screen (unlocking needs gdm's greeter) and deletes lock-warning-shown on every start.
  sudo -n systemctl mask --now gdm >/dev/null 2>&1
  # The Shell says "Screen Lock disabled" once unless this exists; the lock is off on purpose
  touch ~/.local/share/gnome-shell/lock-warning-shown
  python3 - "$(gs get org.gnome.shell enabled-extensions)" "$EXT" > /tmp/og-ext <<'PY'
import ast, sys
cur = sys.argv[1].replace('@as ', '')
l = [e for e in (ast.literal_eval(cur) if cur.strip() else []) if e != 'libgl-unleak@gnomac']
print(repr(l + [sys.argv[2]] if sys.argv[2] not in l else l))
PY
  # Cmd never reaches Linux (OrbStack swallows it); a lone tap of Option opens the overview instead.
  dbus-run-session sh -c "gsettings set org.gnome.shell enabled-extensions \"\$(cat /tmp/og-ext)\" &&
    gsettings set org.gnome.mutter overlay-key Alt_L"
  rm -f /tmp/og-ext
  # The Mac is the security boundary and locks and sleeps itself: GNOME's lock screen would ask for a Linux
  # password the user doesn't have, and there is one user. System defaults with locks, so nothing turns them back on.
  sudo -n install -D -m 644 $D/dconf/00-gnomac /etc/dconf/db/local.d/00-gnomac
  sudo -n install -D -m 644 $D/dconf/00-gnomac.locks /etc/dconf/db/local.d/locks/00-gnomac
  grep -qx system-db:local /etc/dconf/profile/user 2>/dev/null ||
    printf 'user-db:user\nsystem-db:local\n' | sudo -n tee -a /etc/dconf/profile/user >/dev/null
  sudo -n dconf update
}

# Gnomac's wallpaper is each desktop's default, never a setting: one the user picks stays. Both pickers offer it.
BG=/usr/share/backgrounds/gnomac
BGLIST=/usr/share/gnome-background-properties/gnomac.xml
check_gnomewall() {
  same $D/wallpaper/gnomac-light.svg $BG/gnomac-light.svg && same $D/wallpaper/gnomac-dark.svg $BG/gnomac-dark.svg &&
  same $D/wallpaper/gnome-picker.xml $BGLIST && sudo -n cmp -s $D/wallpaper/gnome-default /etc/dconf/db/local.d/10-gnomac-wallpaper
}
apply_gnomewall() {
  sudo -n install -D -m 644 -t $BG $D/wallpaper/gnomac-light.svg $D/wallpaper/gnomac-dark.svg
  sudo -n install -D -m 644 $D/wallpaper/gnome-picker.xml $BGLIST
  sudo -n install -D -m 644 $D/wallpaper/gnome-default /etc/dconf/db/local.d/10-gnomac-wallpaper
  sudo -n dconf update
}

KBG=/usr/share/wallpapers/Gnomac
# Plasma runs what is in here once, when it starts
KBGJS=/usr/share/plasma/shells/org.kde.plasma.desktop/contents/updates/gnomac-wallpaper.js
check_kdewall() {
  same $D/wallpaper/gnomac-light.svg $KBG/contents/images/3840x2400.svg && same $D/wallpaper/gnomac-dark.svg $KBG/contents/images_dark/3840x2400.svg &&
  same $D/wallpaper/kde-metadata.json $KBG/metadata.json && same $D/wallpaper/kde-default.js $KBGJS
}
apply_kdewall() {
  sudo -n install -D -m 644 $D/wallpaper/gnomac-light.svg $KBG/contents/images/3840x2400.svg
  sudo -n install -D -m 644 $D/wallpaper/gnomac-dark.svg $KBG/contents/images_dark/3840x2400.svg
  sudo -n install -D -m 644 $D/wallpaper/kde-metadata.json $KBG/metadata.json
  sudo -n install -D -m 644 $D/wallpaper/kde-default.js $KBGJS
}

WPC=~/.config/wireplumber/wireplumber.conf.d/50-gnomac-volume.conf
check_audio() { same $D/50-gnomac-volume.conf $WPC && same $D/51-gnomac-sound.conf "${WPC%/*}/51-gnomac-sound.conf" && { userbus; systemctl --user is-active -q pipewire-pulse.socket; }; }
apply_audio() {
  install -D -m 644 $D/50-gnomac-volume.conf $WPC; install -m 644 $D/51-gnomac-sound.conf "${WPC%/*}/"
  userbus; systemctl --user try-restart wireplumber
  systemctl --user daemon-reload; systemctl --user start sockets.target  # installed a moment ago, with the user's systemd running: not started by itself
}

BM=~/.config/gtk-3.0/bookmarks
# The Mac's folder that Linux sees, in the sidebar of file windows. Downloads and Documents are Linux's own
check_files() { grep -qxF "file://$GNOMAC_SHARED Gnomac on the Mac" $BM 2>/dev/null && [ -d "$(xdg-user-dir DOWNLOAD)" ]; }
apply_files() {
  mkdir -p ~/.config/gtk-3.0
  grep -qxF "file://$GNOMAC_SHARED Gnomac on the Mac" $BM 2>/dev/null || echo "file://$GNOMAC_SHARED Gnomac on the Mac" >> $BM
  xdg-user-dirs-update
}

UNITS=~/.config/systemd/user
# The session, shared by both desktops. $1: the desktop's session unit; the rest: units of the bridges that always
# listen (they idle until Gnomac connects with the bridge token, see sinkauth.py). Camera and mic are the user's choice.
PASSKEY_BUS=/etc/dbus-1/system.d/gnomac-passkey.conf
passkey_bus() { sed "s/@USER@/$(id -un)/" $D/passkey-bus.conf; }
same_session() {
  same "$1" $UNITS/gnomac-session.service && shift &&
  for u in "$@"; do same "$u" $UNITS/"${u##*/}" && systemctl --user is-enabled -q "${u##*/}" || return 1; done &&
  same $D/units/mac-camera.service $UNITS/mac-camera.service && same $D/units/mac-mic.service $UNITS/mac-mic.service &&
  same $D/units/mac-passkey.service $UNITS/mac-passkey.service && passkey_bus | cmp -s - $PASSKEY_BUS &&
  [ -s ~/.config/gnomac/session.env ] &&
  [ "$(loginctl show-user "$(id -un)" -p Linger --value)" = yes ] &&
  sudo -n cmp -s $D/gnomac.sudoers /etc/sudoers.d/gnomac
}
install_session() {
  mkdir -p $UNITS
  install -m 644 "$1" $UNITS/gnomac-session.service; shift
  install -m 644 "$@" $D/units/mac-camera.service $D/units/mac-mic.service $D/units/mac-passkey.service $UNITS/
  passkey_bus | sudo -n tee $PASSKEY_BUS >/dev/null
  sudo -n busctl call org.freedesktop.DBus / org.freedesktop.DBus ReloadConfig
  session_env
  systemctl --user daemon-reload
  systemctl --user enable gnomac-session.service "${@##*/}"
  systemctl --user restart "${@##*/}"
  # Camera/mic/passkey bridges the user turned on: restart them so a changed sink (or its auth) takes effect now
  for u in mac-camera mac-mic mac-passkey; do ! systemctl --user is-active -q $u || systemctl --user restart $u; done
  sudo -n loginctl enable-linger "$(id -un)"
  sudo -n visudo -cqf $D/gnomac.sudoers && sudo -n install -m 440 $D/gnomac.sudoers /etc/sudoers.d/gnomac
}
# The user manager lacks part of OrbStack's GUI env (Mesa/Vulkan/GSK settings): snapshot it from this orb shell.
# Also run on every open (OrbStack's env can change with its updates). Values with a quote are left out: no
# quoting that both systemd's EnvironmentFile and bash read the same way.
session_env() {
  mkdir -p ~/.config/gnomac
  env | grep -E '^(MESA_|VK_|GSK_|LIBVA_|GST_VAAPI|ANGLE_|QSG_|ELECTRON_|MOZ_|SDL_|CHROMIUM_|WEBKIT_|BROWSER=|NO_AT_BRIDGE=|WAYLAND_DISPLAY=)' \
    | grep -v "['\"\\\\]" | sed -E "s/^([^=]+)=(.*)$/\1='\2'/" > ~/.config/gnomac/session.env.tmp &&
    mv ~/.config/gnomac/session.env.tmp ~/.config/gnomac/session.env
}
check_session() { same_session $D/units/gnomac-session.service $D/units/mac-keys.service; }
apply_session() { userbus; install_session $D/units/gnomac-session.service $D/units/mac-keys.service; }

# ---------- KDE Plasma machines (steps with a kde_ prefix replace desktop, buildtools, viewer, gnome, session) ----------
check_kdedesktop() { rpm -q $KDE_PKGS >/dev/null; }
apply_kdedesktop() { dnf_install $KDE_PKGS; }

# Picture timing in KWin (hold.cpp). KWin's file has a capability: for such a program only a set-user-id library in the system's own
# folder is preloaded. Nothing in it is tied to one KWin: it steps aside by itself when a new one doesn't fit
HOLD=/usr/lib64/libgnomac-hold.so
check_kdehold() { [ -u $HOLD ]; }
apply_kdehold() {
  local t; t=$(mktemp -d)
  # shellcheck disable=SC2046
  g++ -O2 -Wall -fPIC -shared -Wl,-z,lazy -o "$t/h.so" $D/kde/hold.cpp $(pkg-config --cflags Qt6Core)
  sudo -n install -m 4755 "$t/h.so" $HOLD; rm -r "$t"
}

PLACES=~/.local/share/user-places.xbel
check_kde() {
  sudo -n cmp -s $D/kde/kscreenlockerrc /etc/xdg/kscreenlockerrc && sudo -n cmp -s $D/kde/powerdevilrc /etc/xdg/powerdevilrc && sudo -n cmp -s $D/kde/kwinrc /etc/xdg/kwinrc &&
  [ "$(kreadconfig6 --file kded5rc --group Module-kded_plasma_welcome --key autoload)" = false ] &&
  [ "$(kreadconfig6 --file kwalletrc --group Wallet --key Enabled)" = false ] &&
  [ "$(kreadconfig6 --file ksplashrc --group KSplash --key Engine)" = none ] &&
  grep -qF "file://$GNOMAC_SHARED\"" $PLACES 2>/dev/null
}
apply_kde() {
  # The Mac locks and sleeps itself: no Plasma lock screen (it would ask for a Linux password), no dimming,
  # blanking or suspend. System files with [$i]: nothing in the session turns them back on.
  sudo -n install -m 644 $D/kde/kscreenlockerrc $D/kde/powerdevilrc /etc/xdg/
  sudo -n install -m 644 $D/kde/kwinrc /etc/xdg/  # no on-screen keyboard
  # no Welcome Center on the first start or after a Plasma update: without the module that opens it (it writes its own version over any we set). kded5rc: that is the name in KDE 6 too
  kwriteconfig6 --file kded5rc --group Module-kded_plasma_welcome --key autoload --type bool false
  # KWallet would ask for a password; apps use gnome-keyring's passwordless login keyring (trust step), as on GNOME
  kwriteconfig6 --file kwalletrc --group Wallet --key Enabled --type bool false
  # the Mac window has a splash of its own
  kwriteconfig6 --file ksplashrc --group KSplash --key Engine none
  kwriteconfig6 --file ksplashrc --group KSplash --key Theme None
  # The Mac's folder in Dolphin's Places (and every KDE file dialog)
  python3 - "$GNOMAC_SHARED" "$PLACES" <<'PY'
import os, sys
import xml.etree.ElementTree as ET
shared, path = sys.argv[1], sys.argv[2]
url, ns = "file://" + shared, "http://www.freedesktop.org/standards/desktop-bookmarks"
ET.register_namespace("bookmark", ns)
root = ET.parse(path).getroot() if os.path.exists(path) else ET.Element("xbel")  # KDE adds its own places to it
if not any(b.get("href") == url for b in root.iter("bookmark")):
    b = ET.SubElement(root, "bookmark", href=url)
    ET.SubElement(b, "title").text = "Gnomac on the Mac"
    m = ET.SubElement(ET.SubElement(b, "info"), "metadata", owner="http://freedesktop.org")
    ET.SubElement(m, "{%s}icon" % ns, name="computer")
os.makedirs(os.path.dirname(path), exist_ok=True)
ET.ElementTree(root).write(path, encoding="utf-8", xml_declaration=True)
PY
}

KWIN_DROPIN=$UNITS/plasma-kwin_wayland.service.d/gnomac.conf
STOP_DROPIN=$UNITS/plasma-.service.d/gnomac.conf
PORTAL_DROPIN=$UNITS/xdg-desktop-portal.service.d/gnomac.conf
DESK=/etc/systemd/system/desk.service
QUIT=/usr/local/bin/gnomac-quit
KDE_UNITS="$D/kde/mac-clip.service $D/kde/gnomac-off.service $D/units/mac-passkey.service"
desk() { sed "s/@USER@/$(id -un)/" "$1"; }
same_units() {
  local u; for u in "$@"; do same "$u" $UNITS/"${u##*/}" || return 1; done
  passkey_bus | cmp -s - $PASSKEY_BUS
}
install_units() {
  mkdir -p $UNITS
  install -m 644 "$@" $UNITS/
  passkey_bus | sudo -n tee $PASSKEY_BUS >/dev/null
  sudo -n busctl call org.freedesktop.DBus / org.freedesktop.DBus ReloadConfig
  systemctl --user daemon-reload
  ! systemctl --user is-active -q mac-passkey || systemctl --user restart mac-passkey  # the user's choice; if on, a changed one takes effect now
}
check_kdesession() {
  same_units $KDE_UNITS && systemctl --user is-enabled -q mac-clip && desk $D/kde/desk.service | cmp -s - $DESK && [ "$(readlink $QUIT)" = $D/kde/quit.sh ] &&
  same $D/kde/kwin.conf $KWIN_DROPIN && same $D/kde/stop.conf $STOP_DROPIN
}
apply_kdesession() {
  userbus
  install -D -m 644 $D/kde/kwin.conf $KWIN_DROPIN
  install -D -m 644 $D/kde/stop.conf $STOP_DROPIN
  install_units $KDE_UNITS
  systemctl --user enable -q mac-clip; systemctl --user restart mac-clip
  sudo -n ln -sfn $D/kde/quit.sh $QUIT
  desk $D/kde/desk.service | sudo -n tee $DESK >/dev/null; sudo -n systemctl daemon-reload
}

# ---------- Omarchy machines: OrbStack's Arch Linux ARM, with Omarchy's packages on top ----------
OMA=/usr/share/omarchy
OMA_KEY=40DFB630FF42BCFFB047046CF0134EE680CAC571
OMA_PKGS="omarchy-dev omarchy-settings-dev vulkan-virtio vulkan-icd-loader vulkan-headers base-devel python-gobject pipewire-pulse
  pipewire-jack gst-plugin-pipewire rtkit wl-clipboard jq xdg-user-dirs google-chrome"
# Omarchy's own list of apps, without what drives hardware, boots, prints or guards a computer (the Mac does all that), and
# bluez, whose place the phone passkeys take. plocate would index the Mac's disk; a vi is there already
OMA_NOT="asdcontrol|bluez.*|bolt|cups.*|ddcutil|docker.*|podman|crun|gvfs-.*|kernel-modules-hook|kmscon|nss-mdns|omarchy-boot-secure|omarchy-local-ai|omarchy-power-profiles-daemon|plocate|plymouth|qemu-.*|ssh-tpm-agent|system-config-printer|terminus-font|tzupdate|ufw.*|vi|wireless-regdb"
oma_apps() { grep -vE '^(#|$)' $OMA/install/omarchy-base.packages | grep -vxE "$OMA_NOT" | sort -u | comm -12 - <(pacman -Slq | sort -u); }
check_omadesktop() { [ -f ~/.local/state/omarchy/done/finalize-user ] && pacman -Q $OMA_PKGS >/dev/null; }
apply_omadesktop() {
  # Omarchy's key, which signs its packages, and its servers (Arch Linux ARM's packages as Omarchy tested them)
  sudo -n pacman-key --add $D/omarchy/omarchy.asc && sudo -n pacman-key --lsign-key $OMA_KEY
  grep -q '^\[omarchy\]' /etc/pacman.conf ||
    sudo -n sed -i '0,/^\[core\]/s//[omarchy]\nServer = https:\/\/pkgs.omarchy.org\/edge\/$arch\n\n[core]/' /etc/pacman.conf
  # and Arch Linux ARM's own server (http only: the packages are signed), for a file Omarchy's lists but doesn't have yet
  printf 'Server = %s/$arch/$repo\n' https://arm-mirror.omarchy.org http://mirror.archlinuxarm.org | sudo -n tee /etc/pacman.d/mirrorlist >/dev/null
  grep -q '^en_US.UTF-8' /etc/locale.gen || { echo 'en_US.UTF-8 UTF-8' | sudo -n tee -a /etc/locale.gen >/dev/null; sudo -n locale-gen; }
  grep -qs UTF-8 /etc/locale.conf || echo LANG=en_US.UTF-8 | sudo -n tee /etc/locale.conf >/dev/null
  retry sudo -n pacman -Syu --noconfirm --needed $OMA_PKGS
  [ ! -f ~/.local/state/omarchy/done/finalize-user ] || return 0  # an app removed since stays away
  # shellcheck disable=SC2046
  retry sudo -n pacman -S --noconfirm --needed $(oma_apps)
  cp -RnT /etc/skel ~  # the user is older than Omarchy's files for new users
  LANG=en_US.UTF-8 OMARCHY_PATH=$OMA omarchy-provision-user --first-install
}

# What Hyprland is run with, and Cmd as Super
OMAHYPR=~/.local/state/omarchy/toggles/hypr/gnomac.lua  # Omarchy reads what is there last, and never writes over it
check_omawindow() { [ -s $OMAHYPR ] && [ -u /usr/lib/libgnomac-window.so ] && [ -x $D/omarchy/keys ] && [ $D/omarchy/keys -nt $D/omarchy/keys.c ]; }
apply_omawindow() {
  bash $D/omarchy/build.sh
  mkdir -p ${OMAHYPR%/*}
  echo 'hl.config({ render = { direct_scanout = 1 } }) -- Gnomac: a full-screen app draws straight on the Mac, a third less memory traffic for video' > $OMAHYPR
}

OMAWAKE=~/.local/state/omarchy/indicators/stay-awake
OMALOCK=/etc/pam.d/omarchy-lock-password
check_oma() { [ -f $OMAWAKE ] && [ ! -e $OMALOCK ] && [ -x /usr/libexec/rtkit-daemon ] && same $D/gnomac-settings.desktop $APPS/gnomac-settings.desktop; }
apply_oma() {
  # The Mac locks and sleeps itself. Omarchy's lock screen would ask for a Linux password, which the user doesn't have:
  # without this file it says so, and doesn't lock
  sudo -n rm -f $OMALOCK
  mkdir -p ${OMAWAKE%/*}; touch $OMAWAKE  # no screensaver
  install -D -m 644 $D/gnomac-settings.desktop $APPS/gnomac-settings.desktop
  sudo -n systemctl mask -q --now console-getty; sudo -n systemctl reset-failed console-getty  # there is no console: it would fail for ever
  sudo -n mkdir -p /usr/libexec; sudo -n ln -sfn ../lib/rtkit-daemon /usr/libexec/rtkit-daemon  # where rtkit-orbstack.conf has it from Fedora
}

OMA_DROPIN=$UNITS/omarchy-hyprland.service.d/gnomac.conf
OMA_BRIDGES="$D/units/mac-keys.service $D/omarchy/mac-clip.service"
check_omasession() {
  same_session $D/omarchy/gnomac-session.service $OMA_BRIDGES && same $D/omarchy/hyprland.conf $OMA_DROPIN &&
  same $D/omarchy/portal.conf $PORTAL_DROPIN && [ -L $UNITS/graphical-session.target.wants/xdg-desktop-portal.service ]
}
apply_omasession() {
  userbus
  install -D -m 644 $D/omarchy/hyprland.conf $OMA_DROPIN
  install -D -m 644 $D/omarchy/portal.conf $PORTAL_DROPIN
  install_session $D/omarchy/gnomac-session.service $OMA_BRIDGES
  systemctl --user add-wants graphical-session.target xdg-desktop-portal.service
}

# Optional extras
# has_<app>: is it still there at all? (Someone may have removed it inside Linux; the app also asks this for its status.)
has_chrome() { rpm -q google-chrome-stable >/dev/null; }
check_chrome() { has_chrome && grep -q WebRtcPipeWireCamera ~/.local/share/applications/google-chrome.desktop 2>/dev/null; }
apply_chrome() {
  printf '[google-chrome]\nname=google-chrome\nbaseurl=https://dl.google.com/linux/chrome/rpm/stable/aarch64\nenabled=1\ngpgcheck=1\ngpgkey=https://dl.google.com/linux/linux_signing_key.pub\n' |
    sudo -n tee /etc/yum.repos.d/google-chrome.repo >/dev/null
  retry sudo -n rpm --import https://dl.google.com/linux/linux_signing_key.pub
  dnf_install google-chrome-stable
  # Chrome's PipeWire camera (the Mac camera bridge) needs a flag, spelled exactly so: Chrome ignores a name it doesn't know
  # (scripts/e2e-verify.sh and the canary look for it in Chrome). User override, packaged file untouched
  mkdir -p ~/.local/share/applications
  sed -E 's|^(Exec=/usr/bin/google-chrome-stable)|\1 --enable-features=WebRtcPipeWireCamera|' \
    /usr/share/applications/google-chrome.desktop > ~/.local/share/applications/google-chrome.desktop
}

remove_chrome() {
  ! has_chrome || sudo -n dnf remove -y -q google-chrome-stable
  rm -f ~/.local/share/applications/google-chrome.desktop
}

TG=org.telegram.desktop
has_telegram() { flatpak info --user $TG >/dev/null 2>&1; }
check_telegram() { has_telegram; }
apply_telegram() { retry flatpak install --user -y --noninteractive flathub $TG; }
remove_telegram() { ! has_telegram || flatpak uninstall --user -y --noninteractive $TG; }

# There is no WhatsApp for Linux, only other people's apps around its website: this is the website itself, in Chrome,
# in a window of its own. Chrome gives that window this name, so the desktop finds its icon.
WA=~/.local/share/applications/chrome-web.whatsapp.com__-Default.desktop
WAICON=~/.local/share/icons/hicolor/scalable/apps/gnomac-whatsapp.svg
has_whatsapp() { [ -f $WA ] && has_chrome; }
check_whatsapp() { has_whatsapp && [ -f $WAICON ] && grep -q WebRtcPipeWireCamera $WA; }
apply_whatsapp() {
  has_chrome || { echo "WhatsApp needs Google Chrome, which is not installed"; return 1; }
  mkdir -p ${WA%/*} ${WAICON%/*}
  printf '%s\n' '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><rect x="8" y="8" width="112" height="112" rx="26" fill="#25b75a"/><path d="M64 28a36 36 0 0 0-31 54.500L28 100l18-4.700A36 36 0 1 0 64 28z" fill="#fff"/><path d="M52 47c-3 1-6 5-5 10 2 11 13 22 24 24 5 1 9-2 10-5l-1-4-9-4-4 4c-5-2-9-6-11-11l4-4-4-9z" fill="#25b75a"/></svg>' > $WAICON
  printf '[Desktop Entry]\nType=Application\nName=WhatsApp\nComment=WhatsApp Web in Google Chrome\nExec=/usr/bin/google-chrome-stable --enable-features=WebRtcPipeWireCamera --app=https://web.whatsapp.com/\nIcon=gnomac-whatsapp\nTerminal=false\nCategories=Network;InstantMessaging;\nStartupWMClass=chrome-web.whatsapp.com__-Default\n' > $WA
}
remove_whatsapp() { rm -f $WA $WAICON; }

T3_VER=0.1.17
T3_SHA256=1fdafc664f8dc47089733c3b4675d2fddd19a0b0745d7a29fda8e1c681eea17d
T3=~/Applications/t3code/T3-Code-arm64.AppImage
has_t3code() { [ -x $T3 ]; }
check_t3code() { has_t3code && [ -f ~/.local/share/applications/t3code-appimage.desktop ]; }
apply_t3code() {
  mkdir -p ~/Applications/t3code ~/.local/share/applications
  if [ ! -x $T3 ]; then  # the app updates itself from here on: never put an older one back
    retry curl -fsSL -o $T3.part "https://github.com/pingdotgg/t3code/releases/download/v$T3_VER/T3-Code-arm64.AppImage"
    echo "$T3_SHA256  $T3.part" | sha256sum -c --quiet
    chmod +x $T3.part; mv $T3.part $T3
  fi
  printf '[Desktop Entry]\nType=Application\nName=T3 Code\nExec=env -u DISPLAY %s %%U\nIcon=com.t3tools.T3Code.desktop\nTerminal=false\nCategories=Development;\nStartupWMClass=T3Code\n' "$T3" \
    > ~/.local/share/applications/t3code-appimage.desktop
}
remove_t3code() { rm -f $T3 ~/.local/share/applications/t3code-appimage.desktop; }

# Coding agents, each its maker's own build. A link in /usr/local/bin has the command found everywhere at once (any shell,
# the open desktop, T3 Code), without a change to the user's shell files. It also marks the copy as Gnomac's: a command
# that is there without it is the user's own, and is neither replaced nor removed. Settings, sign-ins and history stay.
# (command, program)
has_agent() { [ "$(readlink "/usr/local/bin/$1")" = "$2" ] && [ -x "$2" ]; }
no_other() {
  local there
  there=$(bash -lc "type -P $1" 2>/dev/null) || { [ -e "$2" ] && there=$2; } || return 0
  echo "you have a copy of your own, which Gnomac leaves alone: ${there/#$HOME/\~}"; exit 1
}
add_agent() { # command, program, its maker's installer, what runs that (here it changes no shell files: see each)
  local get; get=$(mktemp)
  [ "$(readlink "/usr/local/bin/$1")" = "$2" ] || { no_other "$1" "$2"; sudo -n ln -s "$2" "/usr/local/bin/$1"; }
  if ! { retry curl -fsSL --proto '=https' -o "$get" "$3" && [ -s "$get" ] && PATH=~/.local/bin:$PATH "${@:4}" "$get" </dev/null; }; then
    rm -f "$get"; [ -x "$2" ] || sudo -n rm -f "/usr/local/bin/$1"
    echo "Could not download or run its installer, $3"; exit 1
  fi
  rm -f "$get"
}
drop_agent() { [ "$(readlink "/usr/local/bin/$1")" != "$2" ] || { sudo -n rm -f "/usr/local/bin/$1"; rm -f "$2"; }; }

# Claude Code: Anthropic's signed packages. Update System updates it, with everything else
CLAUDE_REPO=/etc/yum.repos.d/claude-code.repo
has_claude() { rpm -q claude-code >/dev/null; }
check_claude() { has_claude; }
apply_claude() {
  ! has_claude || return 0
  no_other claude ~/.local/bin/claude
  printf '[claude-code]\nname=Claude Code\nbaseurl=https://downloads.claude.ai/claude-code/rpm/stable\nenabled=1\ngpgcheck=1\nrepo_gpgcheck=1\ngpgkey=https://downloads.claude.ai/keys/claude-code.asc\n' |
    sudo -n tee $CLAUDE_REPO >/dev/null
  dnf_install claude-code || { sudo -n rm -f $CLAUDE_REPO; echo "It could not be downloaded from claude.ai"; exit 1; }
}
remove_claude() { ! has_claude || sudo -n dnf remove -y -q claude-code; sudo -n rm -f $CLAUDE_REPO; }

# Codex keeps its programs in ~/.codex, beside the settings and sign-in: only the programs go
CODEX=~/.local/bin/codex
has_codex() { has_agent codex $CODEX; }
check_codex() { has_codex; }
apply_codex() { add_agent codex $CODEX https://chatgpt.com/codex/install.sh env CODEX_NON_INTERACTIVE=1 sh; }
remove_codex() {
  [ "$(readlink /usr/local/bin/codex)" != $CODEX ] || rm -rf ~/.codex/packages/standalone
  drop_agent codex $CODEX
}

OPENCODE=~/.opencode/bin/opencode
opencode_installer() { bash "$1" --no-modify-path; }
has_opencode() { has_agent opencode $OPENCODE; }
check_opencode() { has_opencode; }
apply_opencode() { add_agent opencode $OPENCODE https://opencode.ai/install opencode_installer; }
remove_opencode() {
  [ "$(readlink /usr/local/bin/opencode)" != $OPENCODE ] || rm -f ${OPENCODE}2
  drop_agent opencode $OPENCODE
}

# Its installer checks the release's signature with openssl
OMP=~/.local/bin/omp
has_omp() { has_agent omp $OMP; }
check_omp() { has_omp; }
apply_omp() { command -v openssl >/dev/null || dnf_install openssl; add_agent omp $OMP https://omp.sh/install sh; }
remove_omp() { drop_agent omp $OMP; }

# Its installer ends with `agy install`, which edits the shell files (a PATH line, aliases): not needed here
AGY=~/.local/bin/agy
agy_installer() { sed -i 's/^\( *"$BINARY_PATH" install\)/\1 --skip-path --skip-aliases/' "$1"; bash "$1"; }
has_agy() { has_agent agy $AGY; }
check_agy() { has_agy; }
apply_agy() { add_agent agy $AGY https://antigravity.google/cli/install.sh agy_installer; }
remove_agy() { drop_agent agy $AGY; }

# Their desktop apps. ChatGPT, which has Codex in it: OpenAI's signed package, which brings its own repository along
has_codexapp() { rpm -q chatgpt >/dev/null; }
check_codexapp() { has_codexapp; }
apply_codexapp() {
  has_codexapp || dnf_install --repofrompath="gnomac-openai,https://persistent.oaistatic.com/codex-app-prod/linux/rpm/aarch64" \
    --setopt=gnomac-openai.gpgcheck=1 --setopt=gnomac-openai.repo_gpgcheck=1 --setopt=gnomac-openai.gpgkey=file://$D/openai.asc chatgpt ||
    { echo "It could not be downloaded from OpenAI"; exit 1; }
}
remove_codexapp() { ! has_codexapp || sudo -n dnf remove -y -q chatgpt; }

# AppImages that update themselves: the newest one, by the checksum in the feed the app itself updates from
app_image() { # folder in ~/Applications, name, window class, link type, its icon in the image, a variable for it (or none); stdin: address and SHA-512 or SHA-256
  local dir=~/Applications/$1 app=~/Applications/$1/$1.AppImage url sum
  mkdir -p "$dir" ~/.local/share/applications
  if [ ! -x "$app" ]; then
    read -r url sum
    [[ $url == https://* ]] || { echo "It could not be downloaded: its maker's server did not answer"; exit 1; }
    retry curl -fsSL --proto '=https' -o "$app.part" "$url"
    echo "$sum  $app.part" | "sha$((${#sum} * 4))sum" -c --quiet
    chmod +x "$app.part"; mv "$app.part" "$app"
  fi
  (cd "$dir" && "$app" --appimage-extract "$5" >/dev/null && mv -f "squashfs-root/$5" icon.png && rm -rf squashfs-root)
  printf '[Desktop Entry]\nType=Application\nName=%s\nExec=env -u DISPLAY%s %s %%U\nIcon=%s/icon.png\nTerminal=false\nCategories=Development;\nStartupWMClass=%s\nMimeType=x-scheme-handler/%s;\n' \
    "$2" "${6:+ $6}" "$app" "$dir" "$3" "$4" > ~/.local/share/applications/gnomac-"$1".desktop
}
has_image() { [ -x ~/Applications/"$1/$1".AppImage ]; }
drop_image() { rm -rf ~/Applications/"$1" ~/.local/share/applications/gnomac-"$1".desktop; }

# 2.6.7 on OrbStack drew with the GPU in a way that made Mesa's Venus driver abort, and the app with it. On our engine it didn't, in one try, but didn't use the GPU either.
# Without a Vulkan driver it draws by itself, on the CPU
has_opencodeapp() { has_image opencode; }
check_opencodeapp() { has_opencodeapp && [ -f ~/.local/share/applications/gnomac-opencode.desktop ]; }
apply_opencodeapp() {
  { has_opencodeapp || retry curl -fsSL --proto '=https' https://opencode.ai/update/api/latest/desktop/opencode |
    python3 -c 'import json, sys; t = json.load(sys.stdin)["metadata"]["targets"]["linux-arm64-appimage"]; print(t["url"], t["sha256"])' 2>/dev/null; } |
    app_image opencode OpenCode ai.opencode.desktop opencode opencode.png VK_DRIVER_FILES=/dev/null
}
remove_opencodeapp() { drop_image opencode; }

has_agyapp() { has_image antigravity; }
check_agyapp() { has_agyapp && [ -f ~/.local/share/applications/gnomac-antigravity.desktop ]; }
apply_agyapp() {
  # what its AppImage starts with; other AppImages bring their own
  { rpm -q fuse fuse-libs >/dev/null && [ -e /usr/lib64/libz.so ]; } || dnf_install fuse fuse-libs zlib-devel
  { has_agyapp || retry curl -fsSL --proto '=https' https://antigravity-hub-auto-updater-974169037036.us-central1.run.app/manifest/latest-arm64-linux-arm64.yml |
    python3 -c 'import base64, re, sys; y = sys.stdin.read(); print(re.search(r"url: (\S+)", y)[1], base64.b64decode(re.search(r"sha512: (\S+)", y)[1]).hex())' 2>/dev/null; } |
    app_image antigravity Antigravity antigravity-app antigravity antigravity-app.png
}
remove_agyapp() { drop_image antigravity; }

"$@"
