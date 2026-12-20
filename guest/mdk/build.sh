#!/bin/bash
# Build the patched mutter-devkit viewer from the installed mutter's Fedora source RPM (reproducible: same SRPM +
# patches in this folder). Output: ./mutter-devkit and ./mutter-devkit.version. Run as root inside the machine.
set -euo pipefail
trap 'echo "mdk/build.sh: failed at line $LINENO: $BASH_COMMAND" >&2' ERR
HERE=$(cd "$(dirname "$0")" && pwd); V=$(rpm -q --qf '%{VERSION}-%{RELEASE}' mutter-devkit)
W=$(mktemp -d /var/tmp/gnomac-mdk.XXXX); trap 'rm -rf "$W"' EXIT; cd "$W"
# Retry download + unpack together: a truncated SRPM from a flaky mirror fails in cpio, not in dnf.
for i in 1 2 3; do rm -f ./*; dnf download -q --source "mutter-$V" && rpm2cpio mutter-*.src.rpm | cpio -idm --quiet && break
  [ $i = 3 ] && exit 1; sleep 5; done
tar xJf mutter-*.tar.xz
cd "$W"/mutter-*/
for p in "$HERE"/*.patch; do patch -s -p1 < "$p"; done
cd mdk; I=../data/dbus-interfaces
for n in RemoteDesktop:remote-desktop ScreenCast:screen-cast Devkit:devkit; do
  gdbus-codegen --interface-prefix org.gnome.Mutter. --c-namespace MdkDBus --generate-c-code "mdk-dbus-${n#*:}" "$I/org.gnome.Mutter.${n%%:*}.xml"
done
glib-compile-resources --generate-source --target=mutter-devkit-resources.c --c-name mutter_devkit mutter-devkit.gresource.xml
glib-compile-resources --generate-header --target=mutter-devkit-resources.h --c-name mutter_devkit mutter-devkit.gresource.xml
printf '#define VERSION "%s"\n#define GETTEXT_PACKAGE "mutter"\n' "$V" > config.h
gcc -O2 -D_GNU_SOURCE -o "$HERE/mutter-devkit.tmp" -I. -I.. -DG_LOG_DOMAIN='"mdk"' mdk-*.c mutter-devkit-resources.c \
  $(pkg-config --cflags --libs gio-unix-2.0 gmodule-no-export-2.0 gtk4 libadwaita-1 libpipewire-0.3 libdrm libei-1.0 xkbcommon epoxy) -lm
mv "$HERE/mutter-devkit.tmp" "$HERE/mutter-devkit"
echo "$V" > "$HERE/mutter-devkit.version"; echo "built $HERE/mutter-devkit (mutter $V + patches)"
