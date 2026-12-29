#!/bin/bash
# gnome-open-setup.sh: GNOME's own half of the clipboard and of closing: a Shell extension, wl-copy/wl-paste that ask it, gnomac-quit. After clip-setup.sh and quit-setup.sh
cd "$(dirname "$0")" || exit 1; tar -C gnome -cf - . | ./ssh.sh 'set -e; T=$(mktemp -d); tar -C $T -xf -; E=gnomac-open@gnomac
sudo rm -rf /usr/share/gnome-shell/extensions/$E; sudo mkdir -p /opt/gnomac/gnome; sudo cp -r $T/$E /usr/share/gnome-shell/extensions/; sudo chown -R root: /usr/share/gnome-shell/extensions/$E; sudo chmod -R a+rX /usr/share/gnome-shell/extensions/$E
for n in wl-copy wl-paste; do sudo install -m755 $T/gnome-clip.py /opt/gnomac/gnome/$n; done; rm -rf $T; echo gnome > ~/.config/gnomac/desktop
sudo sed -i "s/pid_of(.Hyprland. if desktop() == .omarchy. else .plasmashell.)/pid_of({\"omarchy\": \"Hyprland\", \"gnome\": \"gnome-shell\"}.get(desktop(), \"plasmashell\"))/" /opt/gnomac/sinkauth.py; grep -q "gnome-shell" /opt/gnomac/sinkauth.py
mkdir -p ~/.config/systemd/user/mac-clip.service.d; printf "[Service]\nEnvironment=PATH=/opt/gnomac/gnome:/usr/bin\n" > ~/.config/systemd/user/mac-clip.service.d/gnome.conf
grep -q gnomac.Shell /usr/local/bin/gnomac-quit || sudo sed -i "2i pgrep -x gnome-shell >/dev/null && exec busctl --user call dev.gnomac.Shell /dev/gnomac/Shell dev.gnomac.Shell Quit" /usr/local/bin/gnomac-quit
sudo mkdir -p /etc/dconf/db/local.d /etc/dconf/profile; [ -e /etc/dconf/profile/user ] || printf "user-db:user\nsystem-db:local\n" | sudo tee /etc/dconf/profile/user >/dev/null
printf "[org/gnome/shell]\nenabled-extensions=[\x27$E\x27]\ndisable-user-extensions=false\n" | sudo tee /etc/dconf/db/local.d/01-gnomac-open >/dev/null
# locked: after a Shell that ended badly (a killed machine) GNOME turns all extensions off
sudo mkdir -p /etc/dconf/db/local.d/locks; echo /org/gnome/shell/disable-user-extensions | sudo tee /etc/dconf/db/local.d/locks/01-gnomac-open >/dev/null; sudo dconf update
sudo sed -i "s/wayland-\[1-9\]/wayland-[0-9]/" /opt/gnomac/clip-sink.py # wayland-0 is the host on OrbStack, GNOME itself here
export XDG_RUNTIME_DIR=/run/user/$(id -u); systemctl --user daemon-reload; systemctl --user restart mac-clip; sync'
