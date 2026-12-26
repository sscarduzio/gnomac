#!/bin/bash
# Build the patched mutter-devkit viewer from the installed mutter's Fedora source RPM (reproducible: same SRPM +
# patches in this folder). Output: ./mutter-devkit and ./mutter-devkit.version. Run as root inside the machine.
# build.sh <version-release>: for a mutter not installed yet, into ./mutter-devkit.next and ./mutter-devkit.next.version
# (Update System tries that first, so that GNOME never gets a mutter without a viewer).
set -euo pipefail
trap 'echo "mdk/build.sh: failed at line $LINENO: $BASH_COMMAND" >&2' ERR
HERE=$(cd "$(dirname "$0")" && pwd); V=${1:-$(rpm -q --qf '%{VERSION}-%{RELEASE}' mutter-devkit)}
OUT=$HERE/mutter-devkit${1:+.next}; rm -f "$HERE"/mutter-devkit.next*
W=$(mktemp -d /var/tmp/gnomac-mdk.XXXX); trap 'rm -rf "$W"' EXIT; cd "$W"
bash "$HERE/fetch-srpm.sh" mutter "$V"; rpm2cpio mutter-*.src.rpm > src.cpio  # not in a pipe: cpio may stop reading first, which counts as a failure
cpio -idm --quiet < src.cpio
tar xJf mutter-*.tar.xz
cd "$W"/mutter-*/
for p in "$HERE"/*.patch; do patch -s -p1 < "$p"; done
cd mdk; I=../data/dbus-interfaces
for n in RemoteDesktop:remote-desktop ScreenCast:screen-cast Devkit:devkit; do
  gdbus-codegen --interface-prefix org.gnome.Mutter. --c-namespace MdkDBus --generate-c-code "mdk-dbus-${n#*:}" "$I/org.gnome.Mutter.${n%%:*}.xml"
done
glib-compile-resources --generate-source --target=mutter-devkit-resources.c --c-name mutter_devkit mutter-devkit.gresource.xml
glib-compile-resources --generate-header --target=mutter-devkit-resources.h --c-name mutter_devkit mutter-devkit.gresource.xml
P=$(pkg-config --variable=pkgdatadir wayland-protocols)/stable  # for 0009
for x in linux-dmabuf/linux-dmabuf-v1 viewporter/viewporter; do
  wayland-scanner client-header "$P/$x.xml" "${x%%/*}-client.h"; wayland-scanner private-code "$P/$x.xml" "mdk-${x%%/*}-protocol.c"
done
printf '#define VERSION "%s"\n#define GETTEXT_PACKAGE "mutter"\n' "$V" > config.h
gcc -O2 -D_GNU_SOURCE -o "$OUT.tmp" -I. -I.. -DG_LOG_DOMAIN='"mdk"' mdk-*.c mutter-devkit-resources.c \
  $(pkg-config --cflags --libs gio-unix-2.0 gmodule-no-export-2.0 gtk4 gtk4-wayland wayland-client libadwaita-1 libpipewire-0.3 libdrm libei-1.0 xkbcommon epoxy) -lm
mv "$OUT.tmp" "$OUT"
echo "$V" > "$OUT.version"; echo "built $OUT (mutter $V + patches)"
