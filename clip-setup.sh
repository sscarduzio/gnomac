#!/bin/bash
# clip-setup.sh (once): Gnomac's clipboard service in Linux
cd "$(dirname "$0")" || exit 1; T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
# the service is the one of Gnomac itself, on main
git fetch -q --depth 1 "$(git remote get-url origin)" main && git archive FETCH_HEAD guest | tar -C "$T" -xf - || exit 1; G=$T/guest
tar -C "$G" -cf - clip-sink.py sinkauth.py kde/mac-clip.service | ./ssh.sh 'set -e; sudo mkdir -p /opt/gnomac; sudo tar -C /opt/gnomac --no-same-owner -xf -; mkdir -p ~/.config/gnomac ~/.config/systemd/user; echo kde > ~/.config/gnomac/desktop
cp /opt/gnomac/kde/mac-clip.service ~/.config/systemd/user/; rpm -q wl-clipboard >/dev/null || sudo dnf install -yq wl-clipboard; export XDG_RUNTIME_DIR=/run/user/$(id -u); systemctl --user daemon-reload; systemctl --user enable -q mac-clip; systemctl --user restart mac-clip'
