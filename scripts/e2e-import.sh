#!/bin/bash
# Every import and every optional app the imports need, on a machine that is set up (its data and apps are changed: a throwaway one).
#   GNOMAC_DATA=... GNOMAC_SUPPORT_DIR=... GNOMAC_SHARE=... GNOMAC_ENGINE=... BIN=.../Gnomac scripts/e2e-import.sh <machine> [gnome|kde|omarchy]
# The Mac's side is made up (e2e-mac-profile.py): a home folder of its own, no real Chrome profile, key or sign-in.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
: "${GNOMAC_DATA:?not on your own machines}" "${GNOMAC_SUPPORT_DIR:?}" "${GNOMAC_SHARE:?}" "${BIN:?}"
M=$1 D=$GNOMAC_DATA/machines/$1 OUT=target/e2e; mkdir -p $OUT
export GNOMAC_MACHINE=$M GNOMAC_DESKTOP=${2:-kde} GNOMAC_BACKGROUND=1 GNOMAC_PASTEBOARD=gnomac-e2e-import-$$
MAC=$PWD/target/e2e/machome-$M T=/tmp/e2e
mac() { HOME=$MAC GNOMAC_CHROME_SAFE_STORAGE=mock_password GNOMAC_GH_TOKEN=${TOKEN:-gho_madeup} "$BIN" "$@" 2>&1; }  # Gnomac, on that Mac
in_linux() { ssh -q -F /dev/null -i "$D/key" -p "$(cat "$D/port")" -o IdentityAgent=none -o BatchMode=yes -o ConnectTimeout=5 -o UserKnownHostsFile="\"$D/known_hosts\"" t@127.0.0.1 "$@"; }
# with the user session's buses and, on KDE, its Wayland socket
guest() { in_linux "export XDG_RUNTIME_DIR=/run/user/\$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/\$(id -u)/bus; export GNOMAC_E2E=1 \$(systemctl --user show-environment | grep ^WAYLAND_DISPLAY=); $1" </dev/null; }
inside() { guest "python3 $T/scripts/e2e-guest.py $*" 2>&1; }
ok() { local what=$1; shift; if "$@"; then echo "PASS $what"; else echo "FAIL $what"; fi; }
is() { if [ "$2" = "$3" ]; then echo "PASS $1"; else echo "FAIL $1 (want $2, got $3)"; fi; }
desktop() { for _ in $(seq 60); do guest "pgrep -xu \$(id -u) 'plasmashell|gnome-shell|quickshell'" >/dev/null && return; sleep 1; done; return 1; }
says() { # what, text the import must say, seconds it may take, the import
  local what=$1 want=$2 most=$3 s o; shift 3; s=$(date +%s); o=$(mac "$@"); s=$(($(date +%s) - s))
  if [[ $o == *"$want"* ]] && [ $s -le "$most" ] && [[ $o != *Traceback* ]]; then echo "PASS $what (${s} s): $o"; else echo "FAIL $what (${s} s, want '$want' within $most s): $o"; fi
}
quit() { guest "pkill -xu \$(id -u) '$1'; for i in \$(seq 20); do pgrep -xu \$(id -u) '$1' >/dev/null || exit 0; sleep 1; done; pkill -9 -xu \$(id -u) '$1'"; sleep 1; }
omarchy() { [ "$GNOMAC_DESKTOP" = omarchy ]; }
# Omarchy keeps a Chrome running that has no window
PRE=omarchy-browser-prewarm
hidden() { guest "systemctl --user show -P MainPID $PRE"; }
preload() { ! omarchy || guest "systemctl --user $1 $PRE; sleep 3"; }
anew() { local now; sleep 2; now=$(hidden); if [ "${now:-0}" != 0 ] && [ "$now" != "$1" ]; then echo "PASS $2"; else echo "FAIL $2 (was $1, is $now)"; fi; }
starts() { ok "$1 starts from its launcher, shows its window and stays" inside launch "$2" "$3"; }
CHROME=google-chrome.desktop WA=chrome-web.whatsapp.com__-Default.desktop T3=t3code-appimage.desktop
CA=/etc/pki/ca-trust/source/anchors; [ "${2:-kde}" != omarchy ] || CA=/etc/ca-certificates/trust-source/anchors
APPIMAGE='$HOME/Applications/t3code/T3-Code-arm64.AppImage'
{
echo "== $(date '+%F %T') imports: $GNOMAC_DESKTOP on '$M', $("$BIN" version)"
rm -rf "$MAC"; mkdir -p "$MAC"; python3 scripts/e2e-mac-profile.py "$MAC" || exit 1
"$BIN" open; ok "the desktop is open" desktop
tar --no-xattrs -c scripts guest -C "$MAC" c k linux-cookie | in_linux "rm -rf $T; mkdir $T; tar -x -C $T"
omarchy || for a in chrome whatsapp t3code; do "$BIN" install $a >/dev/null || echo "FAIL install $a"; done
preload stop
guest "[ ! -e ~/t3.real ] || mv ~/t3.real $APPIMAGE"   # a run that was stopped left its stand-in (kept in the home folder: /tmp is empty after a restart)
guest 'pkill -fx "sleep 600"'
guest 'rm -rf ~/.config/google-chrome ~/.t3 ~/.config/T3* ~/.config/t3* ~/.ssh/{config,id_e2e,id_e2e.pub}* ~/.config/gh; mkdir -p ~/.config/google-chrome; touch ~/.config/google-chrome/First\ Run'  # no first-start questions
echo "== 1. the apps, before any import"
ok "Chrome draws a page with smooth edges that clears a part of its picture" inside webgl
starts Chrome $CHROME google-chrome
says "importing while Chrome is open in Linux" "Chrome is open in Linux" 20 chrome-import Default
quit chrome
if omarchy; then
  preload start; P=$(hidden); starts "Chrome, by the one without a window," $CHROME google-chrome
  says "importing while it has a window" "Chrome is open in Linux" 20 chrome-import Default; is "and it is left alone" "$P" "$(hidden)"
  guest 'for a in $(hyprctl -i 0 clients -j | jq -r ".[].address"); do hyprctl -i 0 -q dispatch "hl.dsp.window.close({ window = \"address:$a\" })"; done; sleep 3'
  is "its window closed: it runs on" "$P" "$(hidden)"
else
  starts WhatsApp $WA web.whatsapp.com; quit chrome
  starts "T3 Code" $T3 t3code
  says "importing while T3 Code is open in Linux" "T3 Code is open in Linux" 20 t3-import
  quit t3code
fi
echo "== 2. Chrome's profile"
says "the import" "imported 2 cookies, 3 passwords, bookmarks, history" 60 chrome-import Default
! omarchy || anew "$P" "the Chrome without a window was started again"; preload stop
READ='{"bookmarks": ["https://account-bookmark.e2e.example/", "https://bookmark.e2e.example/"], "cookies": {"other": "ünïcode", "session": "made-up-cookie"}, "history": true, "logins": {"account.e2e.example": "pw-own", "both.e2e.example": "pw-both", "own.e2e.example": "pw-own"}}'
is "Linux Chrome has all of it, but no Google sign-in" "$READ" "$(inside chrome | tail -1)"
inside google $T/linux-cookie   # the user signs in to Google in Linux
says "a second import" "imported 2 cookies, 3 passwords" 60 chrome-import Default; preload stop
WITH='{"bookmarks": ["https://account-bookmark.e2e.example/", "https://bookmark.e2e.example/"], "cookies": {"SID": "google-in-linux", "other": "ünïcode", "session": "made-up-cookie"}, "history": true, "logins": {"account.e2e.example": "pw-own", "both.e2e.example": "pw-both", "own.e2e.example": "pw-own"}}'
is "and Linux's own Google sign-in is still there" "$WITH" "$(inside chrome | tail -1)"
starts "Chrome with the import" $CHROME google-chrome; quit chrome; omarchy || { starts "WhatsApp with the import" $WA web.whatsapp.com; quit chrome; }
preload start; P=$(hidden); says "a profile that isn't there" "no Chrome profile 'Nobody'" 20 chrome-import Nobody
! omarchy || anew "$P" "and the Chrome without a window is back after that too"
echo "== 3. T3 Code's settings"
if ! omarchy; then
says "the import" "imported 1 T3 settings and 2 saved items (2 stored)" 90 t3-import
READ='{"labs": true, "mic": null, "storage": {"t3code:cloud-auth": null, "t3code:prompt-stash:v2": "[\"ünïcode 🧙\"]", "t3code:theme": "dark"}}'
is "T3 Code has them after a new start" "$READ" "$(inside t3 | tail -1)"
says "a second import" "2 stored" 90 t3-import
is "and has them still" "$READ" "$(inside t3 | tail -1)"
starts "T3 Code with the import" $T3 t3code; quit t3code
guest "mv $APPIMAGE ~/t3.real; printf '#!/bin/sh\nexit 1\n' > $APPIMAGE; chmod +x $APPIMAGE"
says "T3 Code dying at once" "closed right after it started" 20 t3-import
guest "printf '#!/bin/sh\nexec sleep 600\n' > $APPIMAGE"; says "T3 Code starting but never answering" "did not start within" 125 t3-import
ok "and nothing of it is left running" guest '! pgrep -fx "sleep 600"'
guest "rm $APPIMAGE"
fi
says "T3 Code not installed" "isn't installed in Linux" 20 t3-import
omarchy || guest "mv ~/t3.real $APPIMAGE"
echo "== 4. SSH and GitHub"
guest 'mkdir -m 700 -p ~/.ssh; echo linux-only > ~/.ssh/config'
says "SSH" "imported 3 SSH files" 20 ssh-import
is "Linux reads the Mac's config, Apple's words in it included" "127.0.0.1 e2e-user" "$(guest 'ssh -G e2e-host 2>&1 | sed -nE "s/^(hostname|user) //p" | sort | xargs')"
is "and its key" "$(cut -d' ' -f2 "$MAC/.ssh/id_e2e.pub")" "$(guest 'ssh-keygen -y -f ~/.ssh/id_e2e' | cut -d' ' -f2)"
says "SSH again" "imported 3 SSH files" 20 ssh-import
is "Linux's own file is kept" linux-only "$(guest 'cat ~/.ssh/config.before-import')"
mv "$MAC/.ssh" "$MAC/.ssh.off"; sleep 5; says "a Mac without ~/.ssh" "no ~/.ssh folder" 20 ssh-import
guest "cd $T
  sudo -n cp c $CA/e2e-github.pem; sudo -n update-ca-trust; grep -q api.github.com /etc/hosts || echo 127.0.0.1 api.github.com | sudo -n tee -a /etc/hosts >/dev/null
  sudo -n systemd-run --quiet --unit e2e-github python3 $T/scripts/e2e-github.py $T"
says "GitHub, with a stand-in for its server" "signed in as e2e-user" 200 gh-import
is "gh in Linux is signed in, with the Mac's settings" "e2e-user ssh pr list" "$(guest 'echo $(gh api user -q .login) $(gh config get git_protocol) $(gh alias list | sed "s/^e2e: //")')"
TOKEN=wrong says "GitHub refusing the sign-in" "gh auth login failed" 30 gh-import
guest "sudo -n rm $CA/e2e-github.pem"; guest 'sudo -n systemctl stop e2e-github; sudo -n update-ca-trust; grep -v api.github.com /etc/hosts > /tmp/hosts; sudo -n cp /tmp/hosts /etc/hosts'
echo "== 5. from Gnomac's window, with Linux off"
"$BIN" stop
GNOMAC_PICTURE=$PWD/$OUT/$M-import.png GNOMAC_CLICK="yes,import,1,wait,say" says "Linux is started, and the import goes on" "Imported 2 cookies" 150
! omarchy || { sleep 5; anew 0 "and the Chrome without a window runs"; }
"$BIN" stop
} 2>&1 | tee "$OUT/$M-import.txt"
rm -rf "$MAC"
echo "== $(grep -c ^PASS "$OUT/$M-import.txt") passed, $(grep -c ^FAIL "$OUT/$M-import.txt") failed (log: $OUT/$M-import.txt)"; ! grep ^FAIL "$OUT/$M-import.txt"
